use super::support::{locale_catalog, read, require_text, LOCALES};

#[test]
fn run_failure_reports_phase_and_keeps_retry_state() {
    let workspace_files = read("botserver/crates/botvibe/src/projects_api/workspace_files.rs");
    let run_tier = read("botserver/crates/botvibe/src/projects_api/workspace_run_tier.rs");
    require_text(&workspace_files, "run_prepared_dev_app_phased", "Run uses the phased lifecycle result");
    require_text(&workspace_files, "collect_workspace_locked", "Run snapshots workspace files behind the scaffold lock");
    require_text(&run_tier, "\"phase\": phase", "Run failure responses expose the failed phase");
    require_text(&run_tier, "sanitize_message", "Run failure reasons are sanitized before returning");
    require_text(&run_tier, "collect_workspace_locked", "scaffold-serialized workspace collection helper exists");
    require_text(&run_tier, "let _guard = slot.lock().await;", "Run waits for the per-workspace scaffold lock before snapshotting");
    require_text(&workspace_files, "run_prepared_dev_app_phased", "Run executes the phased lifecycle after the locked snapshot");
    require_text(&workspace_files, "run_failure_response_with_revisions", "Run failure response carries serving/attempted revisions");
    require_text(
        &read("botserver/crates/botvibe/src/vm_lifecycle/recovery.rs"),
        "run_prepared_dev_app_phased",
        "lifecycle exposes a structured failure",
    );
    require_text(
        &read("botserver/crates/botvibe/src/vm_lifecycle/recovery.rs"),
        "reconcile_snapshot(vm.clone(), observation)",
        "VM provider state is reconciled after an app failure",
    );
    let deploy = read("botserver/crates/botvibe/src/vm_incus/run_deploy.rs");
    for phase in [
        "provision",
        "start",
        "file_transfer",
        "app_process",
        "readiness",
        "preview",
        "workspace",
    ] {
        require_text(
            &deploy,
            &format!("RunFailure::new(\"{phase}\""),
            &format!("run deployment tags {phase} failures"),
        );
    }
    let lifecycle = read("botserver/crates/botvibe/src/vm_lifecycle/lifecycle.rs");
    require_text(&lifecycle, "ErrorSanitizer::production()", "VM failures are stored sanitized");
    let reap = read("botserver/crates/botvibe/src/vm_lifecycle/reap.rs");
    require_text(&reap, "existed_before", "first-provision failure distinguishes new instances");
    require_text(
        &reap,
        "if !existed_before {",
        "newly created partial instances are released on failure",
    );
    require_text(
        &reap,
        "self.linux_delete(&inst.container_name)",
        "newly created partial instances are deleted on failure",
    );
}

#[test]
fn run_failure_ui_stays_on_project_and_offers_retry() {
    let shared = read("botui/ui/suite/vibe/vibe-shell/toolbar/01_shared.js");
    let chat_info = read("botui/ui/suite/vibe/vibe-shell/toolbar/02_chat_info.js");
    let status = read("botui/ui/suite/vibe/vibe-shell/toolbar/04_status.js");
    let build = read("botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js");
    require_text(&shared, "showRunFailure", "shared failure presenter exists");
    require_text(&shared, "vibe-run-failed-status", "failure text is localized");
    require_text(&shared, "Press Run to retry", "failure text offers the existing Run retry path");
    require_text(
        &status,
        "error.phase = (data && data.phase) || (data && data.success ? \"preview\" : \"provision\")",
        "Run errors distinguish an unsuccessful Run from a missing successful preview URL",
    );
    require_text(
        &status,
        "typeof data.url === \"string\"\n                    ? data.url.trim() : \"\"",
        "Run accepts only a non-empty string preview URL",
    );
    require_text(&chat_info, "showRunFailure(projectName, error, projectId)", "Run failure displays the phase");
    require_text(&chat_info, "startDevVm(projectId)", "Browser/Run request goes through the dev-VM start");
    require_text(&chat_info, "openBrowser(vm.url)", "Browser opens only the URL returned by a successful Run");
    assert!(
        !chat_info.contains("workspaceServeUrl"),
        "Run failure must not fall back to a static workspace preview"
    );
    assert!(
        !chat_info.contains("resolvePreviewUrl"),
        "Run failure must not fall back to a deployment preview"
    );
    assert!(
        !chat_info.contains("deploy the project to view it"),
        "Run failure must not advise publishing"
    );
    assert!(
        !shared.contains("NO LIVE PREVIEW — DEPLOY TO SEE YOUR APP"),
        "shared preview path must not advise deploying after a dev failure"
    );
    assert!(
        !build.contains("workspaceServeUrl"),
        "Browser command must not fall back to a static preview on failure"
    );
    assert!(
        shared.contains("if (!url || !String(url).trim())") &&
            shared.contains("return false;") &&
            !shared.contains("openSharedApp(\"browser\", {});"),
        "Browser helper must refuse an empty URL instead of opening about:blank"
    );
    assert!(
        build.contains("vibe-run-select-project") && !build.contains("openBrowser(null)"),
        "Browser toolbar must keep the user on project selection without opening a blank tab"
    );
    for phase in [
        "provision",
        "start",
        "file_transfer",
        "app_process",
        "readiness",
        "preview",
        "workspace",
        "unknown",
    ] {
        require_text(
            &shared,
            &format!("vibe-run-phase-{}", phase.replace('_', "-")),
            &format!("UI maps {phase} failure phase"),
        );
    }
}

#[test]
fn run_failure_catalog_keys_exist_in_all_locales() {
    let shared = read("botui/ui/suite/vibe/vibe-shell/toolbar/01_shared.js");
    let keys = [
        "vibe-run-select-project",
        "vibe-run-starting",
        "vibe-run-provisioning",
        "vibe-run-opening-bot",
        "vibe-run-bot-running",
        "vibe-run-bot-hint",
        "vibe-run-opening-browser",
        "vibe-run-running-status",
        "vibe-run-running-hint",
        "vibe-run-running-dev-vm",
        "vibe-run-bot-unavailable",
        "vibe-run-bot-no-vm-hint",
        "vibe-run-failed-status",
        "vibe-run-failed-generic",
        "vibe-run-phase-provision",
        "vibe-run-phase-start",
        "vibe-run-phase-file-transfer",
        "vibe-run-phase-app-process",
        "vibe-run-phase-readiness",
        "vibe-run-phase-preview",
        "vibe-run-phase-workspace",
        "vibe-run-phase-unknown",
    ];
    let chat_info = read("botui/ui/suite/vibe/vibe-shell/toolbar/02_chat_info.js");
    let status = read("botui/ui/suite/vibe/vibe-shell/toolbar/04_status.js");
    let shell_sources = format!("{shared}\n{chat_info}\n{status}");
    for key in keys {
        assert!(
            shell_sources.contains(key),
            "catalog key {key} is referenced by the shell"
        );
        for locale in LOCALES {
            let catalog = locale_catalog(locale, "suite-vibe.ftl");
            assert!(
                catalog.contains(&format!("\n{key} = ")) || catalog.starts_with(&format!("{key} = ")),
                "{locale} catalog is missing {key}"
            );
        }
    }
}
