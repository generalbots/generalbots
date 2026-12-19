//! Offline Rust botcheck regression for issue #4468.
//!
//! Executes the shipped Vibe run modules and the project-scoped status manager
//! inside QuickJS with a minimal DOM. No JavaScript test file or Node runtime is
//! used. Static source/CSS checks assert the overlay stays legible/non-blocking
//! and conflicting commands follow the active generation state.

use rquickjs::{Context, Runtime};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const MAX_JOBS: usize = 20_000;

fn repo_root() -> Result<PathBuf, String> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = manifest.join("../..");
    if root.join("botui/ui/suite/vibe/run/01_state.js").is_file() {
        return Ok(root);
    }
    Err(format!(
        "cannot resolve repository root from {}",
        manifest.display()
    ))
}

fn read(root: &Path, relative: &str) -> Result<String, String> {
    fs::read_to_string(root.join(relative)).map_err(|error| format!("{relative}: {error}"))
}

#[test]
fn vibe_run_overlay_status_and_project_switches_reconcile() {
    let root = match repo_root() {
        Ok(root) => root,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let mut sources = Vec::new();
    for relative in [
        "botui/ui/suite/vibe/run/01_state.js",
        "botui/ui/suite/vibe/run/02_render.js",
        "botui/ui/suite/vibe/run/03_polling.js",
        "botui/ui/suite/vibe/run/04_transport.js",
        "botui/ui/suite/vibe/run/05_sessions.js",
        "botui/ui/suite/vibe/run/06_wire.js",
        "botui/ui/suite/vibe/vibe-shell/toolbar/04_status.js",
    ] {
        match read(&root, relative) {
            Ok(source) => sources.push((relative, source)),
            Err(error) => {
                assert!(false, "{error}");
                return;
            }
        }
    }
    let runtime = match Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            assert!(false, "quickjs runtime: {error}");
            return;
        }
    };
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = match Context::full(&runtime) {
        Ok(context) => context,
        Err(error) => {
            assert!(false, "quickjs context: {error}");
            return;
        }
    };
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(crate::business::products_services::dom_harness::DOM_HARNESS)
            .map_err(|error| format!("load DOM harness: {error}"))?;
        for (name, source) in &sources {
            ctx.eval::<(), _>(source.as_str())
                .map_err(|error| format!("load {name}: {error}"))?;
        }
        ctx.eval::<(), _>(crate::business::products_services::scenarios::SCENARIOS)
            .map_err(|error| format!("load scenarios: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        assert!(false, "{error}");
        return;
    }
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        if jobs >= MAX_JOBS {
            assert!(false, "scenario exceeded its Promise job budget");
            return;
        }
        if runtime.execute_pending_job().is_err() {
            assert!(false, "scenario raised an exception in a Promise job");
            return;
        }
        jobs += 1;
    }
    let raw = context.with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"));
    let raw = match raw {
        Ok(raw) => raw,
        Err(error) => {
            assert!(false, "read scenario result: {error}");
            return;
        }
    };
    let parsed: Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "scenario did not report a JSON result: {error} ({raw})");
            return;
        }
    };
    let passed = parsed.get("pass").and_then(Value::as_u64).unwrap_or(0);
    let failed = parsed.get("fail").and_then(Value::as_u64).unwrap_or(0);
    let failures: Vec<String> = parsed
        .get("failed")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    assert!(
        failed == 0 && passed >= 20,
        "passed={passed} failed={failed} failures={failures:?}"
    );
}

#[test]
fn vibe_overlay_status_and_toolbar_sources_cover_reconciliation() {
    let root = match repo_root() {
        Ok(root) => root,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let css = match read(&root, "botui/ui/suite/vibe/vibe-windows.css") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    let overlay_start = match css.find(".vibe-exec-overlay {") {
        Some(index) => index,
        None => {
            assert!(false, "missing .vibe-exec-overlay block");
            return;
        }
    };
    let overlay_tail = &css[overlay_start..];
    let overlay_end = match overlay_tail.find('}') {
        Some(index) => index,
        None => {
            assert!(false, "unclosed .vibe-exec-overlay block");
            return;
        }
    };
    let overlay_block = &overlay_tail[..overlay_end];
    assert!(overlay_block.contains("position: relative"), "overlay stays in flow and does not cover commands");
    assert!(overlay_block.contains("pointer-events: none"), "overlay never intercepts pointer input");
    assert!(overlay_block.contains("backdrop-filter: none"), "overlay does not blur usable commands");
    assert!(!overlay_block.contains("backdrop-filter: blur"), "overlay blur removed");
    assert!(!overlay_block.contains("pointer-events: auto"), "overlay does not capture clicks");

    let partial = match read(&root, "botui/ui/suite/partials/vibe.html") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(
        partial.contains("id=\"vibeExecOverlay\"") &&
            partial.contains("role=\"status\" aria-live=\"polite\""),
        "overlay is an accessible status region"
    );

    let state_source = match read(&root, "botui/ui/suite/vibe/run/01_state.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(state_source.contains("function reconcileRunVisuals()"));
    assert!(state_source.matches("reconcileRunVisuals();").count() >= 3);
    assert!(state_source.contains("clearVibeAgentStatus(activeProjectId())"));
    assert!(state_source.contains("if (sameSelection)") || state_source.contains("var sameSelection"));
    assert!(state_source.contains("function runBelongsToActiveProject"));

    let polling_source = match read(&root, "botui/ui/suite/vibe/run/03_polling.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(polling_source.contains("activeProjectRunGenerating()"));
    assert!(polling_source.contains("overlay.setAttribute(\"aria-hidden\""));
    assert!(polling_source.contains("String(activeProjectId() || \"\") !== requestedProject"));
    assert!(polling_source.matches("reconcileRunVisuals").count() >= 1);

    let sessions_source = match read(&root, "botui/ui/suite/vibe/run/05_sessions.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(sessions_source.contains("evProject !== activeProject"));
    assert!(sessions_source.contains("belongsToSelectedRun"));
    assert!(sessions_source.contains("projectOutputs[ownerKey]"));
    assert!(sessions_source.matches("syncExecOverlay()").count() >= 1);
    assert!(sessions_source.contains("stopPolling();"));

    let wire_source = match read(&root, "botui/ui/suite/vibe/run/06_wire.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(wire_source.contains("reconcileRunVisuals()"));

    let status_source = match read(&root, "botui/ui/suite/vibe/vibe-shell/toolbar/04_status.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(status_source.contains("vibeAppStatusByProject"));
    assert!(status_source.contains("vibeAgentStatusByProject"));
    assert!(status_source.contains("function toolbarSetVibeStatus(text, state, projectId)"));
    assert!(status_source.contains("function renderVibeStatus()"));

    let build_source = match read(&root, "botui/ui/suite/vibe/vibe-shell/toolbar/05_build.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(build_source.contains("activeProjectRunGenerating"));
    assert!(build_source.contains("vibe-shell-generating"));
    assert!(build_source.contains("vibe-shell-tb-run"));
    assert!(build_source.contains("vibe-shell-tb-deploy"));
    assert!(build_source.contains("src.dataset.state"));

    let controls_source = match read(&root, "botui/ui/suite/vibe/vibe-shell/toolbar/03_controls.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(
        controls_source
            .matches("request.sequence !== branchLoadSequence || request.project !== String(S.projectId() || \"\")")
            .count()
            >= 2,
        "delayed branch loads from a previous project are rejected in then and catch"
    );

    let shared_source = match read(&root, "botui/ui/suite/vibe/vibe-shell/toolbar/01_shared.js") {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{error}");
            return;
        }
    };
    assert!(shared_source.contains("function showRunFailure(projectName, error, projectId)"));
    assert!(shared_source.contains("toolbarSetVibeStatus(text, \"failed\", projectId)"));
    assert!(shared_source.contains("String(S.projectId() || \"\") === String(projectId)"));
}
