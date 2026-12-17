//! Offline Rust botcheck regression for issue #4512 (project delete + UI).
//! Covers the pending project delete response, safe failed phase, locale
//! catalogs and the retained prior VM provisioning contracts.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(
        source.contains(needle),
        "missing {label}: expected {needle:?}"
    );
}

#[test]
fn project_delete_returns_safe_pending_phase_and_locale_retry_ui() {
    let branches = read("botserver/crates/botvibe/src/projects_api/branches.rs");
    let projects = read("botserver/crates/botvibe/src/projects_api/projects.rs");
    let eviction = read("botserver/crates/botvibe/src/eviction.rs");
    let ui = read("botui/ui/suite/vibe/agents/04_project_delete.js");

    contains(
        &branches,
        "pub phase: Option<String>",
        "project response exposes a safe failed phase",
    );
    contains(
        &branches,
        "pub pending: Option<bool>",
        "project response identifies pending deletion",
    );
    contains(
        &branches,
        "crate::eviction::delete_project_assets_report(&project, &lifecycle)",
        "project delete uses report-aware asset cleanup",
    );
    let pending_at = branches
        .find("if !cleanup.vm_cleanup_complete")
        .unwrap_or(0);
    let registry_delete_at = branches
        .find("match registry.delete(id)")
        .unwrap_or(0);
    assert!(
        pending_at > 0 && registry_delete_at > pending_at,
        "project metadata deletion must not run while VM cleanup is unconfirmed"
    );
    contains(
        &branches,
        "return vm_cleanup_pending(phase, message);",
        "project delete returns the safe pending outcome",
    );
    contains(
        &projects,
        "pub(crate) fn vm_cleanup_pending",
        "pending response builder exists",
    );
    contains(
        &projects,
        "code: Some(\"vm_cleanup_pending\".to_string())",
        "pending response carries machine-readable code",
    );
    contains(
        &projects,
        "phase: Some(phase.to_string())",
        "pending response carries safe phase",
    );
    contains(
        &projects,
        "pending: Some(true)",
        "pending response marks retryable pending state",
    );
    contains(
        &eviction,
        "pub struct ProjectAssetCleanup",
        "asset cleanup exposes VM cleanup completion",
    );
    contains(
        &eviction,
        "vm_cleanup_complete: false",
        "incomplete VM cleanup returns incomplete outcome",
    );
    let incomplete_at = eviction
        .find("vm_cleanup_complete: false")
        .unwrap_or(0);
    let purge_at = eviction
        .find("purge_project(p.id)")
        .unwrap_or(0);
    assert!(
        purge_at > 0 && incomplete_at < purge_at,
        "VM cleanup must be confirmed before destructive backup/data cleanup"
    );
    contains(
        &eviction,
        "crate::project_db::drop_project_databases(lifecycle.pool(), p.branch_id, &p.name)",
        "retention contract keeps database disposal in asset cleanup",
    );
    contains(
        &eviction,
        "crate::run_store::delete_runs_for_project(lifecycle.pool(), p.id)",
        "retention contract keeps run cleanup after database disposal",
    );

    contains(
        &ui,
        "data.code === \"vm_cleanup_pending\"",
        "delete dialog handles pending VM cleanup code",
    );
    contains(
        &ui,
        "vibe-project-delete-vm-pending",
        "delete dialog localizes pending VM cleanup message",
    );
    contains(
        &ui,
        "\"vibe-project-delete-phase-\" + phase",
        "delete dialog maps safe phase to catalog key",
    );
    contains(
        &ui,
        "t(\"vibe-project-delete-failed\"",
        "existing delete failure fallback remains intact",
    );

    let keys = [
        "vibe-project-delete-vm-pending",
        "vibe-project-delete-phase-check",
        "vibe-project-delete-phase-stop",
        "vibe-project-delete-phase-delete",
        "vibe-project-delete-phase-confirm",
        "vibe-project-delete-phase-record",
        "vibe-project-delete-phase-ownership",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/suite-vibe.ftl"));
        for key in keys {
            contains(
                &catalog,
                &format!("\n{key} = "),
                &format!("{locale} delete cleanup key {key}"),
            );
        }
        let pending_line = catalog
            .lines()
            .find(|line| line.starts_with("vibe-project-delete-vm-pending = "))
            .unwrap_or("");
        assert!(
            pending_line.contains("{ $name }") && pending_line.contains("{ $phase }"),
            "{locale} pending VM deletion keeps name and phase placeholders"
        );
    }
}

#[test]
fn prior_vm_provisioning_cleanup_contracts_remain_present() {
    let reap = read("botserver/crates/botvibe/src/vm_lifecycle/reap.rs");
    let recovery = read("botserver/crates/botvibe/src/vm_lifecycle/recovery.rs");
    let lifecycle = read("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");

    contains(&reap, "existed_before", "first-provision failure keeps provenance");
    contains(
        &reap,
        "if !existed_before {",
        "first-provision failure only cleans up newly created instances",
    );
    contains(
        &reap,
        "self.linux_delete(&inst.container_name)",
        "newly created partial instances are still released on failure",
    );
    contains(
        &recovery,
        "reconcile_snapshot(vm.clone(), observation)",
        "failed Run still reconciles provider state",
    );
    contains(
        &lifecycle,
        "ErrorSanitizer::production()",
        "VM observations keep sanitized errors",
    );
}
