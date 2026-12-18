//! Offline source contract for Monitoring live-view disposal (#4436).
//!
//! The browser UAT still needs to exercise real detached windows. These checks
//! guard the lifecycle invariants while the page is not running: each mounted
//! owner must abort its own requests/timers, unregister listeners and reject
//! late snapshot or drilldown replies.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    let full = root().join(path);
    fs::read_to_string(&full).unwrap_or_else(|error| panic!("read {}: {error}", full.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: {needle:?}");
}

#[test]
fn telemetry_owner_disposes_polling_and_late_snapshot_replies() {
    let source = read("botui/ui/suite/monitoring/live-telemetry.js");
    contains(&source, "var registry = window.__gbLiveTelemetryRegistry", "owner registry");
    contains(&source, "state.disposed = true;", "idempotent disposal state");
    contains(&source, "clearInterval(state.timer)", "poll interval cleanup");
    contains(&source, "clearTimeout(state.pollTimeout)", "request timeout cleanup");
    contains(&source, "state.controller.abort()", "in-flight snapshot cancellation");
    contains(&source, "state.requestId += 1", "snapshot request invalidation");
    contains(&source, "unbindListeners();", "document listener cleanup");
    contains(&source, "if (state.disposed || !state.attached) return;", "disposed poll guard");
    contains(&source, "state.ownerId !== ownerId || state.requestId !== requestId", "late reply owner guard");
    contains(&source, "window.GBAppLifecycle.onDispose", "instance lifecycle hook");
    contains(&source, "state.displayedSnapshot = null", "detached snapshot release");
    contains(&source, "dropOwner(owner)", "registry owner removal");
}

#[test]
fn drilldown_owner_disposes_tile_requests_and_detached_dom() {
    let source = read("botui/ui/suite/monitoring/live-drilldown.js");
    contains(&source, "state.disposed = true;", "drilldown disposal state");
    contains(&source, "abortTile(state);", "in-flight tile cancellation");
    contains(&source, "state.requestId += 1", "tile request invalidation");
    contains(&source, "state.ownerId !== ownerId || state.requestId !== requestId", "late tile reply guard");
    contains(&source, "unbind(state);", "tile listener cleanup");
    contains(&source, "if (state.panel) state.panel.hidden = true", "hide detached drilldown");
    contains(&source, "window.GBAppLifecycle.onDispose", "drilldown lifecycle hook");
    contains(&source, "state.current = null; state.lastFocus = null; state.panel = null", "release selected tile references");
    contains(&source, "dropOwner(owner)", "drilldown owner removal");
}

#[test]
fn detached_views_cannot_restart_from_visibility_or_close_events() {
    let telemetry = read("botui/ui/suite/monitoring/live-telemetry.js");
    let drilldown = read("botui/ui/suite/monitoring/live-drilldown.js");
    contains(&telemetry, "if (state.disposed || !state.attached) return;", "visibility guard");
    contains(&telemetry, "if (!document.hidden) poll();", "visibility resume only while attached");
    contains(&telemetry, "if (state.windowId && id === state.windowId) { dispose(); return; }", "window close ownership");
    contains(&drilldown, "if (state.windowId && id === state.windowId)", "drilldown window close ownership");
    contains(&drilldown, "function bind(state, disposeOwner)", "drilldown close handler receives its owner disposer");
    contains(&drilldown, "pagehide: disposeOwner", "pagehide releases the same owner as window close");
    contains(&drilldown, "removeEventListener(\"pagehide\", listeners.pagehide)", "detach releases pagehide listener");
    contains(&drilldown, "if (typeof disposeOwner === \"function\") disposeOwner();", "drilldown close invokes the owner disposer");
    assert!(!drilldown.contains("{ dispose(); return; }"), "close handler must not call an out-of-scope disposer");
    contains(&drilldown, "if (state.disposed || !state.attached) return;", "drilldown event guard");
    contains(&drilldown, "if (!state.panel || !state.root || !state.root.isConnected) return;", "detached tile render guard");
}
