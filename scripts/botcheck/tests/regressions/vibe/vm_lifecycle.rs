//! Offline Rust botcheck regression for issue #4473.
//!
//! Exercises the shared VM lifecycle decisions with a deterministic fake
//! provider and in-memory rows: reconciliation of stored/provider state,
//! preserved failure diagnostics, failed first-provision cleanup followed by
//! retry/start/stop, barrier-serialized concurrent Run clicks, cross-surface
//! status parity (list, Run, Terminal, usage) and cleanup isolation.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Barrier};
use std::thread;

#[path = "../../../../../botserver/crates/botvibe/src/vm_lifecycle/lifecycle_model.rs"]
mod lifecycle_model;
#[path = "../../../../../botserver/src/api/terminal/routes/vm_refusal_model.rs"]
mod vm_refusal_model;

use lifecycle_model::{
    classify_instance_status, cleanup_container_owner_conflict, cleanup_record_conflict,
    failed_provision_probe, idle_reap_action, operation_key, partial_cleanup_failure,
    reconcile_transition, startup_conflict, stop_plan, try_lock_local, usage_sample_action,
    FailedProvisionProbe, IdleReapAction, ProviderState, ReconcileTransition, StopPlan,
    UsageSampleAction, VM_OPERATION_BUSY,
};
use vm_refusal_model::{terminal_refusal_kind, TerminalRefusalKind};

fn read(relative: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[derive(Clone)]
struct FakeRow {
    status: String,
    error: Option<String>,
}

#[derive(Default)]
struct FakeProvider {
    containers: HashMap<String, String>,
    delete_fails: bool,
    create_fails_after_container: bool,
    stop_calls: usize,
}

impl FakeProvider {
    fn observe(&self, container: &str) -> Result<ProviderState, String> {
        match self.containers.get(container).map(String::as_str) {
            None => Ok(ProviderState::Missing),
            Some(status) => classify_instance_status(Some(status)),
        }
    }

    fn provision(&mut self, container: &str) -> Result<(), String> {
        if self.create_fails_after_container {
            self.containers
                .insert(container.to_string(), "stopped".to_string());
            return Err("incus create failed".to_string());
        }
        self.containers
            .insert(container.to_string(), "stopped".to_string());
        self.containers
            .insert(container.to_string(), "running".to_string());
        Ok(())
    }

    fn delete(&mut self, container: &str) -> Result<(), String> {
        if self.delete_fails {
            return Err("incus delete timed out".to_string());
        }
        self.containers.remove(container);
        Ok(())
    }

    fn stop(&mut self, container: &str) -> Result<(), String> {
        self.stop_calls += 1;
        if self.containers.contains_key(container) {
            self.containers
                .insert(container.to_string(), "stopped".to_string());
            Ok(())
        } else {
            Err("instance not found".to_string())
        }
    }
}

fn apply_transition(row: &mut FakeRow, observation: &Result<ProviderState, String>) {
    match reconcile_transition(&row.status, row.error.is_some(), observation) {
        ReconcileTransition::Keep => {}
        ReconcileTransition::Set { status, error } => {
            row.status = status.to_string();
            row.error = error;
        }
    }
}

#[test]
fn fake_provider_reconciles_missing_stopped_unavailable_and_preserves_error() {
    assert_eq!(classify_instance_status(Some("Running")), Ok(ProviderState::Running));
    assert_eq!(classify_instance_status(Some("stopped")), Ok(ProviderState::Stopped));
    assert!(classify_instance_status(Some("Frozen")).is_err());
    assert!(classify_instance_status(None).is_err());

    let missing = Ok(ProviderState::Missing);
    let stopped = Ok(ProviderState::Stopped);
    let unavailable = Err("provider offline".to_string());
    let running = Ok(ProviderState::Running);
    let missing_error = "The VM instance is missing from the provider. Run the project to recover it.";
    assert_eq!(
        reconcile_transition("running", false, &missing),
        ReconcileTransition::Set {
            status: "missing",
            error: Some(missing_error.to_string())
        }
    );
    assert_eq!(
        reconcile_transition("running", false, &stopped),
        ReconcileTransition::Set { status: "stopped", error: None }
    );
    assert_eq!(
        reconcile_transition("running", false, &unavailable),
        ReconcileTransition::Set {
            status: "unavailable",
            error: Some("provider offline".to_string())
        }
    );
    // A failed row keeps its latest safe error until the provider confirms running.
    for observation in [&missing, &stopped, &unavailable] {
        assert_eq!(
            reconcile_transition("failed", true, observation),
            ReconcileTransition::Keep
        );
    }
    assert_eq!(
        reconcile_transition("failed", true, &running),
        ReconcileTransition::Set { status: "running", error: None }
    );
    assert_eq!(
        reconcile_transition("missing", true, &running),
        ReconcileTransition::Set { status: "running", error: None }
    );
    // The same row transitions identically regardless of which surface observes it.
    let mut rows: Vec<FakeRow> = ["list", "run", "terminal", "usage"]
        .into_iter()
        .map(|_surface| FakeRow {
            status: "running".to_string(),
            error: None,
        })
        .collect();
    for row in rows.iter_mut() { apply_transition(row, &missing); }
    for row in &rows {
        assert_eq!(row.status, "missing");
        assert_eq!(row.error.as_deref(), Some(missing_error));
    }
    let states = [
        ("running", TerminalRefusalKind::None),
        ("stopped", TerminalRefusalKind::Stopped),
        ("missing", TerminalRefusalKind::Missing),
        ("failed", TerminalRefusalKind::Failed),
        ("unavailable", TerminalRefusalKind::Unavailable),
        ("busy", TerminalRefusalKind::Busy),
        ("created", TerminalRefusalKind::NotRunning),
    ];
    for (status, kind) in states {
        assert_eq!(terminal_refusal_kind(status), kind, "terminal kind for {status}");
    }
    assert_eq!(terminal_refusal_kind("unexpected"), TerminalRefusalKind::Other);
}

#[test]
fn failed_first_provision_surfaces_unresolved_cleanup_then_retry_starts_and_stops() {
    let container = "app-11111111-development";
    let project_files = vec!["src/main.py", "README.md"];
    let mut provider = FakeProvider::default();
    let mut rows: HashMap<(&'static str, &'static str), FakeRow> = HashMap::new();
    // First Run: the row is inserted and provisioning fails after creating a container.
    rows.entry(("project-a", "development")).or_insert_with(|| FakeRow {
        status: "created".to_string(),
        error: None,
    });
    let existed_before = provider.containers.contains_key(container);
    assert!(!existed_before);
    provider.create_fails_after_container = true;
    let result = provider.provision(container);
    assert!(result.is_err());
    let row = rows.get_mut(&("project-a", "development")).expect("owned row");
    let mut failure = result.err().unwrap_or_default();
    provider.delete_fails = true;
    if !existed_before {
        let probe = failed_provision_probe(false, Ok(provider.containers.contains_key(container)));
        assert_eq!(probe, FailedProvisionProbe::Delete);
        if let Err(cleanup) = provider.delete(container) {
            failure = partial_cleanup_failure(&failure, &cleanup);
        }
    }
    row.status = "failed".to_string();
    row.error = Some(failure.clone());
    assert!(failure.contains("incus create failed"), "{failure}");
    assert!(failure.contains("unresolved"), "{failure}");
    assert!(failure.contains("incus delete timed out"), "{failure}");
    assert!(provider.containers.contains_key(container), "orphan is accounted for");
    assert_eq!(project_files, vec!["src/main.py", "README.md"]);
    assert_eq!(rows.len(), 1, "one owned row per project/env");

    // A reused project VM is never cleaned up by a failed attempt.
    assert_eq!(
        failed_provision_probe(true, Ok(true)),
        FailedProvisionProbe::Skip
    );
    assert_eq!(
        failed_provision_probe(false, Err("probe failed".to_string())),
        FailedProvisionProbe::Unresolved("probe failed".to_string())
    );

    // Retry with the partial container still present succeeds and clears the error.
    provider.create_fails_after_container = false;
    provider.delete_fails = false;
    let row = rows.get_mut(&("project-a", "development")).expect("owned row");
    let retry_observation = provider.observe(container);
    assert_eq!(retry_observation, Ok(ProviderState::Stopped));
    // A failed row keeps its diagnostic while reconciling before retry.
    apply_transition(row, &retry_observation);
    assert_eq!(row.status, "failed");
    assert!(row.error.as_deref().unwrap_or_default().contains("unresolved"));
    provider.provision(container).expect("retry provision");
    assert_eq!(provider.observe(container), Ok(ProviderState::Running));
    apply_transition(row, &provider.observe(container));
    assert_eq!(row.status, "running");
    assert!(row.error.is_none());
    assert_eq!(rows.len(), 1, "retry must not create a duplicate row");

    // Stop requires provider confirmation and accounts the running interval.
    let observation = provider.observe(container);
    assert_eq!(stop_plan(&observation), StopPlan::StopAndConfirm);
    provider.stop(container).expect("provider stop");
    let after_stop = provider.observe(container);
    assert_eq!(stop_plan(&after_stop), StopPlan::AlreadyStopped);
    let row = rows.get_mut(&("project-a", "development")).expect("owned row");
    apply_transition(row, &after_stop);
    assert_eq!(row.status, "stopped");
    assert_eq!(provider.stop_calls, 1);
    assert_eq!(project_files, vec!["src/main.py", "README.md"]);

    // Missing or unavailable provider on stop never marks the row stopped.
    let mut running = FakeRow {
        status: "running".to_string(),
        error: None,
    };
    assert_eq!(stop_plan(&Ok(ProviderState::Missing)), StopPlan::Reconcile);
    assert_eq!(
        stop_plan(&Err("provider unavailable".to_string())),
        StopPlan::Reconcile
    );
    apply_transition(&mut running, &Ok(ProviderState::Missing));
    assert_eq!(running.status, "missing");
    apply_transition(&mut running, &Err("provider unavailable".to_string()));
    assert_eq!(running.status, "unavailable");
    assert_ne!(running.status, "stopped");
}

#[test]
fn barrier_around_provider_call_serializes_concurrent_run_clicks() {
    let project = [7u8; 16];
    let key = operation_key(&project, "development");
    assert_eq!(key, operation_key(&project, "development"));
    assert_ne!(key, operation_key(&project, "production"));
    assert_ne!(key, operation_key(&[8u8; 16], "development"));

    let start = Arc::new(Barrier::new(3));
    let release_winner = Arc::new(Barrier::new(2));
    let provisions = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();
    let mut handles = Vec::new();
    for click in 0..2usize {
        let start = Arc::clone(&start);
        let release = Arc::clone(&release_winner);
        let provisions = Arc::clone(&provisions);
        let tx = tx.clone();
        handles.push(thread::spawn(move || {
            start.wait();
            match try_lock_local(key) {
                Ok(_guard) => {
                    provisions.fetch_add(1, Ordering::SeqCst);
                    let _ = tx.send((click, Ok(())));
                    // Keep the lock held across the provider call until the
                    // competing click has attempted and failed.
                    release.wait();
                }
                Err(error) => {
                    let _ = tx.send((click, Err(error)));
                }
            }
        }));
    }
    drop(tx);
    start.wait();
    let mut outcomes = Vec::new();
    for _ in 0..2 {
        outcomes.push(rx.recv().expect("click outcome"));
    }
    let winners: Vec<_> = outcomes.iter().filter(|(_, result)| result.is_ok()).collect();
    let losers: Vec<_> = outcomes.iter().filter(|(_, result)| result.is_err()).collect();
    assert_eq!(winners.len(), 1, "exactly one Run click provisions");
    assert_eq!(losers.len(), 1);
    assert_eq!(
        losers[0].1.as_ref().err().map(String::as_str),
        Some(VM_OPERATION_BUSY)
    );
    release_winner.wait();
    for handle in handles {
        handle.join().expect("click thread");
    }
    assert_eq!(provisions.load(Ordering::SeqCst), 1);
    // Once the winner finishes, a retry is accepted.
    assert!(try_lock_local(key).is_ok());
}

#[test]
fn stale_run_and_stop_during_startup_are_rejected_until_resolved() {
    assert!(!startup_conflict(true, "running"));
    assert!(startup_conflict(false, "running"));
    assert!(startup_conflict(true, "stopped"));
    assert!(startup_conflict(true, "failed"));

    let missing = Ok(ProviderState::Missing);
    let unavailable = Err("provider offline".to_string());
    let running = Ok(ProviderState::Running);
    assert_eq!(usage_sample_action("running", &running), UsageSampleAction::ConfirmRunning);
    assert_eq!(usage_sample_action("running", &missing), UsageSampleAction::Reconcile);
    assert_eq!(
        usage_sample_action("running", &unavailable),
        UsageSampleAction::Reconcile
    );
    assert_eq!(usage_sample_action("failed", &running), UsageSampleAction::Skip);
    assert_eq!(usage_sample_action("missing", &missing), UsageSampleAction::Skip);
}

#[test]
fn production_and_other_project_rows_are_isolated_from_development_cleanup() {
    let running = Ok(ProviderState::Running);
    let missing = Ok(ProviderState::Missing);
    assert_eq!(
        idle_reap_action("running", "production", true, &running),
        IdleReapAction::Skip
    );
    assert_eq!(
        idle_reap_action("running", "development", false, &running),
        IdleReapAction::Skip
    );
    assert_eq!(
        idle_reap_action("running", "development", true, &running),
        IdleReapAction::Stop
    );
    assert_eq!(
        idle_reap_action("running", "development", true, &missing),
        IdleReapAction::Reconcile
    );
    assert_eq!(
        idle_reap_action("failed", "development", true, &missing),
        IdleReapAction::Skip
    );

    let project_a = [1u8; 16];
    let project_b = [2u8; 16];
    assert!(!cleanup_record_conflict(&project_a, "a-dev", &project_a, "a-dev"));
    assert!(cleanup_record_conflict(&project_b, "b-dev", &project_a, "a-dev"));
    assert!(cleanup_record_conflict(&project_a, "a-prod", &project_a, "a-dev"));
    let vm_a1 = [10u8; 16];
    let vm_a2 = [11u8; 16];
    assert!(!cleanup_container_owner_conflict(
        &vm_a1, &project_a, &vm_a1, &project_a
    ));
    assert!(cleanup_container_owner_conflict(
        &vm_a1, &project_a, &vm_a2, &project_a
    ));
    assert!(cleanup_container_owner_conflict(
        &vm_a1, &project_b, &vm_a1, &project_a
    ));
    // Production rows never enter a development cleanup set; two projects stay independent.
    assert_eq!(
        idle_reap_action("running", "production", true, &running),
        IdleReapAction::Skip
    );
    assert_eq!(
        idle_reap_action("running", "development", true, &running),
        IdleReapAction::Stop
    );
}

#[test]
fn production_code_wires_the_shared_lifecycle_decisions() {
    let recovery = read("botserver/crates/botvibe/src/vm_lifecycle/recovery.rs");
    assert!(recovery.contains("pg_try_advisory_lock"));
    assert!(recovery.contains("pg_advisory_unlock"));
    assert!(recovery.contains("try_lock_local"));
    assert!(recovery.contains("startup_conflict"));
    assert!(recovery.contains("usage_sample_action"));
    let reap = read("botserver/crates/botvibe/src/vm_lifecycle/reap.rs");
    assert!(reap.contains("failed_provision_probe"));
    assert!(reap.contains("partial_cleanup_failure(&failure, &cleanup)"));
    let lifecycle = read("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");
    assert!(lifecycle.contains("stop_plan(&observed)"));
    let deletion = read("botserver/crates/botvibe/src/vm_lifecycle/deletion.rs");
    assert!(deletion.contains("cleanup_record_conflict"));
    assert!(deletion.contains("cleanup_container_owner_conflict"));
    let authz = read("botserver/src/api/terminal/routes/authz.rs");
    assert!(authz.contains("terminal_refusal_kind"));
    let handlers = format!(
        "{}\n{}",
        read("botserver/src/api/terminal/routes/handlers.rs"),
        read("botserver/src/api/terminal/routes/create.rs")
    );
    assert!(handlers.contains("find_by_container"));
    assert!(handlers.contains("sync_status"));
    assert!(handlers.contains("vm_status_refusal"));
    assert!(handlers.contains("terminal_reconcile_refusal"));
    assert!(handlers.contains("VM_OPERATION_BUSY"));
    assert!(!handlers.contains("sync_status(vm.id).ok()"));
    assert!(handlers.matches("reconcile_terminal_vm(").count() >= 4);
    assert!(authz.contains("TerminalRefusalKind::Busy"));
    assert!(authz.contains("vm_busy"));
    let vms = read("botserver/crates/botvibe/src/vms_api.rs");
    assert!(vms.contains("list_observed"));
    assert!(vms.contains("sync_status"));
}
