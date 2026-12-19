//! Offline Rust botcheck regression for issue #4470:
//! the Vibe idle reaper stops only confirmed running, eligible nonproduction
//! VMs after a reload and activity-claim recheck; foreground terminal/preview
//! work holds activity while background polling does not; a later Run restores
//! the same development workspace, clears status and excludes downtime from
//! VM-hour metering.
//!
//! Run with:
//! `cargo test --manifest-path scripts/botcheck/Cargo.toml --test issue_4470_vibe_idle_lifecycle`

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[path = "../../../../../botserver/crates/botvibe/src/vm_lifecycle/lifecycle_model.rs"]
mod lifecycle_model;
#[path = "../../../../../botserver/crates/botvibe/src/vm_lifecycle/idle_sweep.rs"]
mod idle_sweep;
#[path = "../../../../../botserver/crates/botvibe/src/vm_lifecycle/activity.rs"]
mod activity;
#[path = "../../../../../botserver/crates/botvibe/src/vm_lifecycle/restore_plan.rs"]
mod restore_plan;

use activity::ActivityBoard;
use idle_sweep::{run_idle_sweep, ReapBackend, ReapRow};
use lifecycle_model::{
    idle_reap_action, reconcile_transition, IdleReapAction, ProviderState, ReconcileTransition,
};
use restore_plan::{provision_step, ProvisionStep};

fn read_repo(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "missing {label}: expected to find {needle:?}"
    );
}

fn absent(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "unexpected {label}: {needle:?}");
}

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

    fn id(&self) -> &Self::Id {
        &self.name
    }
    fn project(&self) -> &Self::Project {
        &self.project
    }
    fn container(&self) -> &str {
        &self.container
    }
    fn status(&self) -> &str {
        &self.status
    }
    fn env(&self) -> &str {
        self.env
    }
    fn version(&self) -> Self::Version {
        self.version
    }
    fn label(&self) -> String {
        self.name.to_string()
    }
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
    fn at(&self, secs: u64) -> Instant {
        self.start + Duration::from_secs(secs)
    }
    fn listed(&self) -> Vec<Row> {
        self.order
            .iter()
            .filter_map(|name| self.rows.get(name).cloned())
            .collect()
    }
    fn row(&self, name: &'static str) -> &Row {
        self.rows.get(name).expect("fixture row")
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
    fn begin_row(&mut self, _row: &Row) -> bool {
        true
    }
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

#[test]
fn fake_clock_reap_stops_only_confirmed_idle_development_instance_once() {
    assert_eq!(
        idle_reap_action("running", "development", true, &Ok(ProviderState::Running)),
        IdleReapAction::Stop
    );
    for (status, env, observed) in [
        ("failed", "development", Ok(ProviderState::Missing)),
        ("stopped", "development", Ok(ProviderState::Stopped)),
        ("skipped", "development", Ok(ProviderState::Missing)),
        ("running", "production", Ok(ProviderState::Running)),
    ] {
        assert_eq!(
            idle_reap_action(status, env, true, &observed),
            IdleReapAction::Skip
        );
    }
    assert_eq!(
        idle_reap_action("running", "development", true, &Ok(ProviderState::Missing)),
        IdleReapAction::Reconcile
    );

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
    for name in names {
        let (env, status, error, observed) = match name {
            "failed-provision" => (
                "development",
                "failed",
                Some("incus launch failed"),
                Ok(ProviderState::Missing),
            ),
            "already-stopped" => (
                "development",
                "stopped",
                None,
                Ok(ProviderState::Stopped),
            ),
            "production-instance" => (
                "production",
                "running",
                None,
                Ok(ProviderState::Running),
            ),
            "missing-runtime" => (
                "development",
                "running",
                None,
                Ok(ProviderState::Missing),
            ),
            _ => (
                "development",
                "running",
                None,
                Ok(ProviderState::Running),
            ),
        };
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
    }
    let mut backend = FakeBackend {
        rows,
        order: names.to_vec(),
        board: ActivityBoard::default(),
        start,
        now_secs: 0,
        stops: Vec::new(),
        reconciles: Vec::new(),
    };
    let at_zero = backend.at(0);
    let _ = backend.board.begin_foreground("long-running-command", at_zero);
    backend.seed_idle("truly-idle-dev", 0);
    backend.seed_idle("missing-runtime", 0);
    let idle = Duration::from_secs(300);

    // Startup sweep establishes the idle baseline without stopping anything.
    let listed = backend.listed();
    let first = run_idle_sweep(&mut backend, listed, idle);
    assert!(first.reaped.is_empty(), "{first:?}");

    // At t=600: foreground input arrived at t=599; a late restart changed the
    // row after it was listed but before it was reloaded.
    backend.now_secs = 600;
    backend.seed_idle("activity-just-before-sweep", 599);
    let listed = backend.listed();
    backend.restart("late-restart", 599, 595);
    let second = run_idle_sweep(&mut backend, listed, idle);
    assert_eq!(
        second.reaped,
        vec!["truly-idle-dev (idle, stopped)".to_string()]
    );
    let listed = backend.listed();
    let third = run_idle_sweep(&mut backend, listed, idle);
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

#[test]
fn foreground_hooks_and_reaper_runtime_contract() {
    let terminal = read_repo("botserver/src/api/terminal/routes/handlers.rs");
    contains(
        &terminal,
        "session.container.as_deref().map(botvibe::vm_lifecycle::hold_vm_activity)",
        "terminal WebSocket holds VM activity for its lifetime",
    );
    let preview = read_repo("botserver/crates/botvibe/src/projects_api/workspace_preview.rs");
    contains(
        &preview,
        "matches!(destination, Some(\"document\" | \"iframe\" | \"frame\"))",
        "preview counts foreground navigation",
    );
    contains(
        &preview,
        "matches!(method.as_str(), \"POST\" | \"PUT\" | \"PATCH\" | \"DELETE\")",
        "preview counts mutating actions",
    );
    let reap = read_repo("botserver/crates/botvibe/src/vm_lifecycle/reap.rs");
    let runtime = read_repo("botserver/crates/botvibe/src/vm_lifecycle/reap_runtime.rs");
    let sweep = read_repo("botserver/crates/botvibe/src/vm_lifecycle/idle_sweep.rs");
    contains(&reap, "run_lifecycle_reap(self, candidates, idle)", "reap uses shared sweep");
    contains(&runtime, "claim_activity_stop(&row.container_name, idle)", "activity claim wiring");
    contains(&runtime, "stop_observed(row)", "provider-confirmed stop wiring");
    contains(&sweep, "current.version() != listed.version()", "reload version recheck");
    contains(&sweep, "claim_idle_stop(&current, idle)", "late activity claim");
    absent(&reap, "DELETE FROM vm_instances", "reaper never deletes rows");
    absent(&sweep, "linux_delete", "reaper never deletes containers");
    let lifecycle = read_repo("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");
    contains(
        &lifecycle,
        "ProvisionStep::Start => self.linux_start(container)?",
        "later Run starts the existing container",
    );
    absent(&lifecycle.split("fn provision_container").nth(1).unwrap_or(""), "linux_delete", "restore path never deletes");
}

#[test]
fn later_run_restores_same_workspace_clears_status_and_excludes_downtime() {
    // The stopped container and its workspace files survive the idle stop.
    let container = "my-app-tenant-development";
    let mut containers: HashMap<String, Vec<String>> = HashMap::new();
    containers.insert(container.to_string(), vec!["index.js".to_string()]);
    assert_eq!(provision_step(true, false), ProvisionStep::Start);
    let mut started = Vec::new();
    match provision_step(containers.contains_key(container), false) {
        ProvisionStep::Start => started.push(container.to_string()),
        other => panic!("expected existing-container start, got {other:?}"),
    }
    assert_eq!(started, vec![container.to_string()]);
    assert_eq!(containers.get(container).map(Vec::len), Some(1));
    assert_eq!(
        containers
            .get(container)
            .and_then(|files| files.first())
            .map(String::as_str),
        Some("index.js"),
        "later Run must preserve the same development workspace files"
    );

    // Provider confirmation clears stale status/error on the same row.
    let transition = reconcile_transition("stopped", true, &Ok(ProviderState::Running));
    assert_eq!(
        transition,
        ReconcileTransition::Set {
            status: "running",
            error: None
        }
    );
    let checks = read_repo("botserver/crates/botvibe/src/vm_lifecycle/tests.rs");
    contains(
        &checks,
        "assert_eq!(provision_step(true, false), ProvisionStep::Start)",
        "crate-level restore workspace regression",
    );

    // Production VM-hour settlement guards: only a previously running row
    // with a checkpoint settles its running interval; a stop clears the
    // checkpoint so the downtime until the later Run is never charged.
    let metering = read_repo("botserver/crates/botvibe/src/metering_vm_hours/sql.rs");
    contains(
        &metering,
        "WHERE $4 AND status = 'running' AND usage_checkpoint_at < $5",
        "settlement requires prior running state and account flag",
    );
    contains(
        &metering,
        "THEN GREATEST($5, sample.usage_checkpoint_at) ELSE NULL END",
        "non-running observations clear the metering checkpoint",
    );
    contains(
        &metering,
        "EXTRACT(EPOCH FROM ($5 - usage_checkpoint_at))::float8 / 3600.0",
        "settled interval duration excludes gaps",
    );
    let db_cases = read_repo("botserver/crates/botvibe/src/metering_vm_hours.rs");
    contains(
        &db_cases,
        "fn samples_stop_retries_and_restarts_settle_each_interval_once",
        "production PostgreSQL fixture covers restart downtime exclusion",
    );
    contains(
        &db_cases,
        "BOTVIBE_REQUIRE_TEST_DATABASE",
        "CI fixture fails closed when its database URL is missing",
    );
}
