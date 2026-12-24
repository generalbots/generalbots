//! Offline regression fixtures for #4464 — automatic Vibe dev-VM cleanup.
//!
//! Runs the shipped toolbar and window code inside the botcheck QuickJS
//! fixture runner (no Node, no browser, no server).

use super::run;
use super::{vibe_stop_dev_vm_cases, vibe_stop_dev_vm_setup};
use std::fs;
use std::path::Path;

#[test]
fn vibe_automatic_dev_vm_cleanup_fixtures() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source = format!(
        "{}\n{}",
        vibe_stop_dev_vm_setup::SOURCE,
        vibe_stop_dev_vm_cases::SOURCE
    );
    let result = run(&root, &source)
        .map_err(|error| format!("issue 4464 fixture run: {error}"))?;
    assert!(
        result.contains("1 passed, 0 failed"),
        "unexpected fixture result: {result}"
    );
    Ok(())
}

#[test]
fn vibe_automatic_cleanup_contracts_and_locales() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |rel: &str| {
        fs::read_to_string(root.join(rel))
            .map_err(|error| format!("read {rel}: {error}"))
    };
    let controls = read("botui/ui/suite/vibe/vibe-shell/toolbar/03_controls.js")?;
    let devvm = read("botui/ui/suite/vibe/vibe-shell/toolbar/03_dev_vm.js")?;
    let partial = read("botui/ui/suite/partials/vibe.html")?;
    assert!(!controls.contains("|| vms[0]"), "first-row fallback must be removed");
    assert!(
        partial.contains("vibe-shell/toolbar/03_dev_vm.js"),
        "dev VM module must be loaded"
    );
    assert!(devvm.contains("env !== \"development\""), "cleanup requires development env");
    assert!(devvm.contains("status !== \"running\""), "cleanup requires a live running target");
    assert!(
        devvm.contains("developmentRows.length > 1"),
        "ambiguous development rows are rejected"
    );
    assert!(devvm.contains("PROJECT_SELECTION_EPOCH"), "selection epoch guards late responses");
    assert!(devvm.contains("AUTO_DEV_VM_RELEASED"), "duplicate close/switch is deduplicated");
    assert!(devvm.contains("reportDevVmReleaseFailure"), "failed cleanup is reported");
    let keys = [
        "vibe-dev-workspace-stop-failed",
        "vibe-dev-vm-lookup-invalid",
        "vibe-dev-vm-lookup-failed",
        "vibe-dev-vm-stop-invalid",
        "vibe-dev-vm-stop-failed",
        "vibe-dev-vm-stop-mismatch",
        "vibe-dev-vm-stop-unconfirmed",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let ftl = read(&format!("botlib/locales/{locale}/suite-vibe.ftl"))?;
        for key in keys {
            assert!(ftl.contains(&format!("{key} =")), "{locale} missing {key}");
        }
    }
    let workspace = read("botserver/crates/botvibe/src/projects_api/workspace_files.rs")?;
    assert!(
        workspace.contains("\"vm_id\": vm.id"),
        "run response exposes instance identity"
    );
    Ok(())
}
