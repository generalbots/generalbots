use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct Activity {
    last: Instant,
    active: usize,
    stopping: bool,
}

impl Activity {
    fn is_idle(self, now: Instant, idle: Duration) -> bool {
        self.active == 0 && !self.stopping && now.saturating_duration_since(self.last) > idle
    }
}

/// Per-instance foreground activity state. Methods take the clock explicitly so
/// the same decisions can be driven by a fake clock in offline tests.
#[derive(Default)]
pub(crate) struct ActivityBoard {
    entries: HashMap<String, Activity>,
    first_sweep: Option<Instant>,
}

impl ActivityBoard {
    pub(crate) fn begin_foreground(&mut self, container: &str, now: Instant) -> Result<(), String> {
        let entry = self
            .entries
            .entry(container.to_string())
            .or_insert(Activity { last: now, active: 0, stopping: false });
        if entry.stopping {
            return Err("The idle VM is stopping. Run the project again before reconnecting.".to_string());
        }
        entry.active += 1;
        Ok(())
    }

    pub(crate) fn end_foreground(&mut self, container: &str, now: Instant) {
        if let Some(entry) = self.entries.get_mut(container) {
            entry.active = entry.active.saturating_sub(1);
            entry.last = now;
        }
    }

    pub(crate) fn claim_idle_stop(&mut self, container: &str, now: Instant, idle: Duration) -> bool {
        let startup = *self.first_sweep.get_or_insert(now);
        self.entries.retain(|_, entry| {
            entry.active > 0 || entry.stopping || now.saturating_duration_since(entry.last) <= idle
        });
        let entry = self
            .entries
            .entry(container.to_string())
            .or_insert(Activity { last: startup, active: 0, stopping: false });
        if !entry.is_idle(now, idle) {
            return false;
        }
        entry.stopping = true;
        true
    }

    pub(crate) fn release_stop_claim(&mut self, container: &str) {
        if let Some(entry) = self.entries.get_mut(container) {
            if entry.stopping {
                entry.stopping = false;
            }
        }
    }
}

fn activity() -> &'static Mutex<ActivityBoard> {
    static ACTIVITY: OnceLock<Mutex<ActivityBoard>> = OnceLock::new();
    ACTIVITY.get_or_init(|| Mutex::new(ActivityBoard::default()))
}

/// Held for the duration of foreground work on this instance.
pub struct VmActivity {
    container: String,
    stopping: bool,
}

impl Drop for VmActivity {
    fn drop(&mut self) {
        let now = Instant::now();
        if let Ok(mut board) = activity().lock() {
            if self.stopping {
                board.release_stop_claim(&self.container);
            } else {
                board.end_foreground(&self.container, now);
            }
        }
    }
}

pub fn hold_vm_activity(container: &str) -> Result<VmActivity, String> {
    let now = Instant::now();
    let mut board = activity().lock().map_err(|_| "VM activity tracker is unavailable")?;
    board.begin_foreground(container, now)?;
    Ok(VmActivity { container: container.to_string(), stopping: false })
}

pub(super) fn claim_idle_stop(container: &str, idle: Duration) -> Option<VmActivity> {
    let now = Instant::now();
    let mut board = activity().lock().ok()?;
    if !board.claim_idle_stop(container, now, idle) {
        return None;
    }
    Some(VmActivity { container: container.to_string(), stopping: true })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_inactive_instances_older_than_the_budget_can_stop() {
        let start = Instant::now();
        let elapsed = start + Duration::from_secs(600);
        let budget = Duration::from_secs(300);
        let idle = Activity { last: start, active: 0, stopping: false };
        assert!(idle.is_idle(elapsed, budget));
        assert!(!Activity { active: 1, ..idle }.is_idle(elapsed, budget));
        assert!(!Activity { stopping: true, ..idle }.is_idle(elapsed, budget));
        assert!(!Activity { last: elapsed - Duration::from_secs(1), ..idle }.is_idle(elapsed, budget));
    }

    #[test]
    fn activity_board_claims_once_and_blocks_new_work_while_stopping() {
        let start = Instant::now();
        let budget = Duration::from_secs(300);
        let now = start + Duration::from_secs(600);
        let mut board = ActivityBoard::default();
        assert!(!board.claim_idle_stop("bootstrap", start, budget));
        board.begin_foreground("vm", start).expect("hold");
        assert!(!board.claim_idle_stop("vm", now, budget));
        board.end_foreground("vm", now - Duration::from_secs(10));
        assert!(!board.claim_idle_stop("vm", now, budget));
        board.end_foreground("vm", now - Duration::from_secs(301));
        assert!(board.claim_idle_stop("vm", now, budget));
        assert!(board.begin_foreground("vm", now).is_err());
        assert!(!board.claim_idle_stop("vm", now, budget));
        board.release_stop_claim("vm");
        assert!(board.begin_foreground("vm", now).is_ok());
    }

    #[test]
    fn fake_clock_reap_stops_only_confirmed_idle_development_instance_once() {
        use super::super::idle_sweep::{run_idle_sweep, ReapBackend, ReapRow};
        use super::super::lifecycle_model::{
            reconcile_transition, ProviderState, ReconcileTransition,
        };
        use std::collections::HashMap;

        #[derive(Clone)]
        struct Row {
            name: &'static str,
            project: &'static str,
            env: &'static str,
            container: String,
            status: String,
            version: u64,
            error: Option<String>,
            observed: Result<ProviderState, String>,
        }
        impl ReapRow for Row {
            type Project = &'static str;
            type Id = &'static str;
            type Version = u64;
            fn id(&self) -> &Self::Id { &self.name }
            fn project(&self) -> &Self::Project { &self.project }
            fn container(&self) -> &str { &self.container }
            fn status(&self) -> &str { &self.status }
            fn env(&self) -> &str { self.env }
            fn version(&self) -> Self::Version { self.version }
            fn label(&self) -> String { self.name.to_string() }
        }

        struct FakeBackend {
            rows: HashMap<&'static str, Row>,
            order: Vec<&'static str>,
            board: ActivityBoard,
            start: Instant,
            now_secs: u64,
            stops: Vec<&'static str>,
            reconciles: Vec<&'static str>,
        }
        impl FakeBackend {
            fn listed(&self) -> Vec<Row> {
                self.order
                    .iter()
                    .filter_map(|name| self.rows.get(name).cloned())
                    .collect()
            }
            fn row(&self, name: &'static str) -> &Row {
                self.rows.get(name).expect("fixture row")
            }
            fn at(&self, secs: u64) -> Instant {
                self.start + Duration::from_secs(secs)
            }
            fn seed_idle(&mut self, container: &str, secs: u64) {
                let at = self.at(secs);
                let _ = self.board.begin_foreground(container, at);
                self.board.end_foreground(container, at);
            }
            fn restart(&mut self, name: &'static str, version: u64, activity_secs: u64) {
                if let Some(row) = self.rows.get_mut(name) {
                    row.version = version;
                }
                let at = self.at(activity_secs);
                let _ = self.board.begin_foreground(name, at);
                self.board.end_foreground(name, at);
            }
        }
        impl ReapBackend<Row> for FakeBackend {
            fn begin_row(&mut self, _row: &Row) -> bool { true }
            fn end_row(&mut self, _row: &Row) {}
            fn reload(&mut self, row: &Row) -> Result<Row, String> {
                self.rows
                    .get(row.name)
                    .cloned()
                    .ok_or_else(|| "row disappeared".to_string())
            }
            fn claim_idle_stop(&mut self, row: &Row, idle: Duration) -> bool {
                let now = self.at(self.now_secs);
                self.board.claim_idle_stop(&row.container, now, idle)
            }
            fn release_idle_stop(&mut self, row: &Row) {
                self.board.release_stop_claim(&row.container);
            }
            fn observe(&mut self, row: &Row) -> Result<ProviderState, String> {
                self.row(row.name).observed.clone()
            }
            fn stop(&mut self, row: Row) -> Result<(), String> {
                self.stops.push(row.name);
                if let Some(state) = self.rows.get_mut(row.name) {
                    state.status = "stopped".to_string();
                    state.version += 1;
                    state.observed = Ok(ProviderState::Stopped);
                }
                Ok(())
            }
            fn reconcile(
                &mut self,
                row: Row,
                observed: Result<ProviderState, String>,
            ) -> Result<(), String> {
                self.reconciles.push(row.name);
                if let Some(state) = self.rows.get_mut(row.name) {
                    match reconcile_transition(&row.status, row.error.is_some(), &observed) {
                        ReconcileTransition::Keep => {}
                        ReconcileTransition::Set { status, error } => {
                            state.status = status.to_string();
                            state.error = error;
                            state.version += 1;
                        }
                    }
                }
                Ok(())
            }
        }

        let start = Instant::now();
        let names = [
            "activity-just-before-sweep",
            "long-running-command",
            "truly-idle-dev",
            "failed-provision",
            "already-stopped",
            "production-instance",
            "late-restart",
            "missing-runtime",
        ];
        let mut rows = HashMap::new();
        let mut insert = |name: &'static str, env: &'static str, status: &'static str,
                          error: Option<&str>, observed: Result<ProviderState, String>| {
            rows.insert(
                name,
                Row {
                    name,
                    project: "project",
                    env,
                    container: name.to_string(),
                    status: status.to_string(),
                    version: 100,
                    error: error.map(str::to_string),
                    observed,
                },
            );
        };
        insert("activity-just-before-sweep", "development", "running", None, Ok(ProviderState::Running));
        insert("long-running-command", "development", "running", None, Ok(ProviderState::Running));
        insert("truly-idle-dev", "development", "running", None, Ok(ProviderState::Running));
        insert("failed-provision", "development", "failed", Some("incus launch failed"), Ok(ProviderState::Missing));
        insert("already-stopped", "development", "stopped", None, Ok(ProviderState::Stopped));
        insert("production-instance", "production", "running", None, Ok(ProviderState::Running));
        insert("late-restart", "development", "running", None, Ok(ProviderState::Running));
        insert("missing-runtime", "development", "running", None, Ok(ProviderState::Missing));
        drop(insert);
        let mut backend = FakeBackend {
            rows,
            order: names.to_vec(),
            board: ActivityBoard::default(),
            start,
            now_secs: 0,
            stops: Vec::new(),
            reconciles: Vec::new(),
        };
        // Long-running foreground command holds activity; the idle fixtures
        // became idle at t=0, before the startup sweep baseline.
        let active_at = backend.at(0);
        let _ = backend.board.begin_foreground("long-running-command", active_at);
        backend.seed_idle("truly-idle-dev", 0);
        backend.seed_idle("missing-runtime", 0);
        let budget = Duration::from_secs(300);

        // Startup sweep at t=0 establishes the idle baseline.
        let listed = backend.listed();
        let first = run_idle_sweep(&mut backend, listed, budget);
        assert!(first.reaped.is_empty(), "{first:?}");

        // Sweep at t=600: activity arrived at t=599, and a late restart
        // changed the row after it was listed but before reload.
        backend.now_secs = 600;
        backend.seed_idle("activity-just-before-sweep", 599);
        // A stale listing for a different project must not stop the VM,
        // even when its version and row id happen to match.
        let mut stale = backend.row("truly-idle-dev").clone();
        stale.project = "former-project";
        let skipped = run_idle_sweep(&mut backend, vec![stale], budget);
        assert!(skipped.reaped.is_empty());
        assert!(backend.stops.is_empty());
        let listed = backend.listed();
        backend.restart("late-restart", 599, 595);
        let second = run_idle_sweep(&mut backend, listed, budget);
        assert_eq!(
            second.reaped,
            vec!["truly-idle-dev (idle, stopped)".to_string()]
        );
        let listed = backend.listed();
        let third = run_idle_sweep(&mut backend, listed, budget);
        assert!(third.reaped.is_empty(), "{third:?}");
        assert_eq!(backend.stops, vec!["truly-idle-dev"]);
        assert_eq!(backend.reconciles, vec!["missing-runtime"]);

        assert_eq!(backend.row("activity-just-before-sweep").status, "running");
        assert_eq!(backend.row("long-running-command").status, "running");
        assert_eq!(backend.row("truly-idle-dev").status, "stopped");
        assert_eq!(backend.row("failed-provision").status, "failed");
        assert_eq!(
            backend.row("failed-provision").error.as_deref(),
            Some("incus launch failed")
        );
        assert_eq!(backend.row("already-stopped").status, "stopped");
        assert_eq!(backend.row("production-instance").status, "running");
        assert_eq!(backend.row("late-restart").status, "running");
        assert_eq!(backend.row("late-restart").version, 599);
        assert_eq!(backend.row("missing-runtime").status, "missing");
        assert!(backend
            .row("missing-runtime")
            .error
            .as_deref()
            .unwrap_or("")
            .contains("missing from the provider"));
    }
}
