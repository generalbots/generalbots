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

fn activity() -> &'static Mutex<HashMap<String, Activity>> {
    static ACTIVITY: OnceLock<Mutex<HashMap<String, Activity>>> = OnceLock::new();
    ACTIVITY.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Held for the duration of foreground work on this instance.
pub struct VmActivity {
    container: String,
    stopping: bool,
}

impl Drop for VmActivity {
    fn drop(&mut self) {
        if let Ok(mut entries) = activity().lock() {
            if let Some(entry) = entries.get_mut(&self.container) {
                if self.stopping {
                    entry.stopping = false;
                } else {
                    entry.active = entry.active.saturating_sub(1);
                    entry.last = Instant::now();
                }
            }
        }
    }
}

pub fn hold_vm_activity(container: &str) -> Result<VmActivity, String> {
    let mut entries = activity().lock().map_err(|_| "VM activity tracker is unavailable")?;
    let entry = entries.entry(container.to_string()).or_insert_with(|| Activity {
        last: Instant::now(),
        active: 0,
        stopping: false,
    });
    if entry.stopping {
        return Err("The idle VM is stopping. Run the project again before reconnecting.".to_string());
    }
    entry.active += 1;
    Ok(VmActivity { container: container.to_string(), stopping: false })
}

pub(super) fn claim_idle_stop(container: &str, idle: Duration) -> Option<VmActivity> {
    static FIRST_SWEEP: OnceLock<Instant> = OnceLock::new();
    let now = Instant::now();
    let startup = *FIRST_SWEEP.get_or_init(|| now);
    let mut entries = activity().lock().ok()?;
    entries.retain(|_, entry| {
        entry.active > 0 || entry.stopping || now.saturating_duration_since(entry.last) <= idle
    });
    let entry = entries.entry(container.to_string()).or_insert(Activity {
        last: startup,
        active: 0,
        stopping: false,
    });
    if !entry.is_idle(now, idle) {
        return None;
    }
    entry.stopping = true;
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
    fn fake_clock_reap_stops_only_confirmed_idle_development_instance_once() {
        use super::super::recovery::ProviderState;
        use super::super::reap::{idle_reap_action, IdleReapAction};

        struct FakeClock {
            start: Instant,
            now_secs: u64,
        }
        impl FakeClock {
            fn now(&self) -> Instant {
                self.start + Duration::from_secs(self.now_secs)
            }
            fn at(&self, secs: u64) -> Instant {
                self.start + Duration::from_secs(secs)
            }
        }
        struct ScenarioRow {
            name: &'static str,
            status: &'static str,
            env: &'static str,
            last_secs: u64,
            active: usize,
            observed: Result<ProviderState, String>,
        }
        #[derive(Default)]
        struct RecordingStop {
            calls: Vec<&'static str>,
        }
        impl RecordingStop {
            fn record(&mut self, name: &'static str) {
                self.calls.push(name);
            }
        }

        let clock = FakeClock {
            start: Instant::now(),
            now_secs: 600,
        };
        let budget = Duration::from_secs(300);
        let mut rows = vec![
            ScenarioRow {
                name: "activity-just-before-sweep",
                status: "running",
                env: "development",
                last_secs: 599,
                active: 0,
                observed: Ok(ProviderState::Running),
            },
            ScenarioRow {
                name: "long-running-command",
                status: "running",
                env: "development",
                last_secs: 120,
                active: 1,
                observed: Ok(ProviderState::Running),
            },
            ScenarioRow {
                name: "truly-idle-dev",
                status: "running",
                env: "development",
                last_secs: 0,
                active: 0,
                observed: Ok(ProviderState::Running),
            },
            ScenarioRow {
                name: "failed-provision",
                status: "failed",
                env: "development",
                last_secs: 0,
                active: 0,
                observed: Ok(ProviderState::Missing),
            },
            ScenarioRow {
                name: "already-stopped",
                status: "stopped",
                env: "development",
                last_secs: 0,
                active: 0,
                observed: Ok(ProviderState::Stopped),
            },
            ScenarioRow {
                name: "production-instance",
                status: "running",
                env: "production",
                last_secs: 0,
                active: 0,
                observed: Ok(ProviderState::Running),
            },
            ScenarioRow {
                name: "late-restart",
                status: "running",
                env: "development",
                last_secs: 595,
                active: 0,
                observed: Ok(ProviderState::Running),
            },
            ScenarioRow {
                name: "missing-runtime",
                status: "running",
                env: "development",
                last_secs: 0,
                active: 0,
                observed: Ok(ProviderState::Missing),
            },
        ];
        let mut stops = RecordingStop::default();
        for _sweep in 0..2 {
            for row in rows.iter_mut() {
                let activity = Activity {
                    last: clock.at(row.last_secs),
                    active: row.active,
                    stopping: false,
                };
                let idle_eligible = activity.is_idle(clock.now(), budget);
                match idle_reap_action(row.status, row.env, idle_eligible, &row.observed) {
                    IdleReapAction::Stop => {
                        stops.record(row.name);
                        row.status = "stopped";
                    }
                    IdleReapAction::Reconcile => row.status = "missing",
                    IdleReapAction::Skip => {}
                }
            }
        }
        assert_eq!(stops.calls, vec!["truly-idle-dev"]);
        let failed = rows
            .iter()
            .find(|row| row.name == "failed-provision")
            .expect("failed row");
        assert_eq!(failed.status, "failed");
        let production = rows
            .iter()
            .find(|row| row.name == "production-instance")
            .expect("production row");
        assert_eq!(production.status, "running");
        let idle = rows
            .iter()
            .find(|row| row.name == "truly-idle-dev")
            .expect("idle row");
        assert_eq!(idle.status, "stopped");
    }
}
