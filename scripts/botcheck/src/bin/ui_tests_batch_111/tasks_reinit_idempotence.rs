use super::support::{
    code_only_strip_block_comments, count_matches, forbid_match, forbid_text, line_count, read,
    require_match, require_text, span,
};
use regex::Regex;

const STATE: &str = "botui/ui/suite/tasks/tasks-scoped-state.js";
const PROGRESS: &str = "botui/ui/suite/tasks/tasks-scoped-progress.js";
const HTML: &str = "botui/ui/suite/tasks/tasks.html";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";

const BIND_KEYS: &[&str] = &[
    "boot-afterSwap",
    "detail-afterSwap",
    "intent-beforeRequest",
    "intent-afterRequest",
    "intent-enter",
    "intent-input",
    "filter-click",
    "search-input",
    "nav-click",
    "log-toggle",
    "keydown",
];

#[test]
fn tasks_reinit_no_top_level_const_or_let_survives() {
    let state_raw = read(STATE);
    let progress_raw = read(PROGRESS);
    let state = code_only_strip_block_comments(&state_raw);
    let progress = code_only_strip_block_comments(&progress_raw);
    for (name, src) in [(STATE, &state), (PROGRESS, &progress)] {
        assert!(
            line_count(src) > 300,
            "non-vacuity: {name} is no longer a shipped module"
        );
        forbid_match(src, r"(?m)^(?:const|let)\s", &format!("{name} top-level const/let"));
        forbid_text(src, "const tasksWindow", &format!("{name} redeclares tasksWindow"));
        forbid_text(src, "let tasksWindow", &format!("{name} redeclares tasksWindow"));
    }
    require_text(&state, "function getTasksWindow()", "window resolved per call");
    require_text(&progress, "getTasksWindow()", "listener module resolves window same way");
    require_text(&state, "window.TasksRuntime", "shared state namespaced on window");
}

#[test]
fn tasks_reinit_one_guarded_initializer_and_binder() {
    let raw = read(STATE);
    let state = code_only_strip_block_comments(&raw);
    assert_eq!(
        count_matches(&state, "window.TasksRuntime = {"),
        1,
        "TasksRuntime created by exactly one guarded initializer"
    );
    require_text(&state, "if (!window.TasksRuntime) {", "namespace creation is guarded");
    require_text(&state, "new WeakMap()", "per-element bindings use WeakMap");
    let bind = span(&raw, "function tasksBindOnce(el, key)", "\nfunction parseTaskStatsFragment");
    assert!(
        bind.len() > 250,
        "non-vacuity: tasksBindOnce body must be substantial, got {}",
        bind.len()
    );
    for needle in [
        "var seen = window.TasksRuntime.bound.get(el);",
        "if (seen[key]) return false;",
        "seen[key] = true;",
        "return true;",
    ] {
        require_text(&bind, needle, "tasksBindOnce");
    }
    assert_eq!(
        count_matches(&state, "function scheduleTasksInit()"),
        1,
        "exactly one guarded scheduler"
    );
    let schedule = span(
        &state,
        "function scheduleTasksInit()",
        "\nsetTimeout(scheduleTasksInit, 100)",
    );
    for needle in [
        "tasksBindOnce(w, \"boot-afterSwap\")",
        "typeof rt.setupListeners !== \"function\"",
        "rt.initRetries++ < 40",
        "setTimeout(scheduleTasksInit, 50)",
        "initTasksApp();",
    ] {
        require_text(&schedule, needle, "scheduleTasksInit");
    }
    require_text(&state, "setTimeout(scheduleTasksInit, 100);", "boot starts from 100ms timer");
}

#[test]
fn tasks_reinit_setup_event_listeners_published_and_called_via_namespace() {
    let state_raw = read(STATE);
    let state = code_only_strip_block_comments(&state_raw);
    let progress = code_only_strip_block_comments(&read(PROGRESS));
    require_text(&progress, "function setupEventListeners()", "listener setup defined in module");
    require_text(
        &progress,
        "window.TasksRuntime.setupListeners = setupEventListeners;",
        "owner publishes setup before caller can run",
    );
    let defined_at = progress.find("function setupEventListeners()");
    let published_at = progress.find("window.TasksRuntime.setupListeners = setupEventListeners;");
    let publish_ok = match (defined_at, published_at) {
        (Some(defined), Some(published)) => published > defined,
        _ => false,
    };
    assert!(publish_ok, "publication must follow definition in same script");

    let init = span(&state_raw, "function initTasksApp()", "\nfunction findPendingManifest");
    assert!(
        init.len() > 300,
        "non-vacuity: initTasksApp body must be substantial, got {}",
        init.len()
    );
    require_text(
        &init,
        "typeof window.TasksRuntime.setupListeners !== \"function\"",
        "cross-module call gated for direct init calls",
    );
    require_text(&init, "window.TasksRuntime.setupListeners();", "published setup invoked");
    forbid_text(&init, "setupEventListeners(", "no bare cross-module identifier call");
    forbid_text(&state, "setupEventListeners(", "state module never calls bare identifier");
    let at_gate = init.find("typeof window.TasksRuntime.setupListeners");
    let at_call = init.find("window.TasksRuntime.setupListeners();");
    let order_ok = match (at_gate, at_call) {
        (Some(gate), Some(call)) => call > gate,
        _ => false,
    };
    assert!(order_ok, "readiness gate must precede first call");
}

#[test]
fn tasks_reinit_every_listener_registration_is_guarded() {
    let state_raw = read(STATE);
    let progress_raw = read(PROGRESS);
    let state = code_only_strip_block_comments(&state_raw);
    let progress = code_only_strip_block_comments(&progress_raw);
    for key in BIND_KEYS.iter().copied() {
        let in_progress = matches!(
            key,
            "filter-click" | "search-input" | "nav-click" | "log-toggle" | "keydown"
        );
        let src = if in_progress { &progress } else { &state };
        let pattern = format!(r#"tasksBindOnce\([^"\n]*"{}""#, Regex::escape(key));
        require_match(src, &pattern, &format!("listener key {key} bound once"));
    }
    assert!(
        count_matches(&state, "tasksBindOnce(") >= 6,
        "state module must guard all of its listeners"
    );
    assert!(
        count_matches(&progress, "tasksBindOnce(") >= 5,
        "listener module must guard all of its listeners"
    );
    let listeners = span(
        &progress_raw,
        "function setupEventListeners()",
        "\nif (!window.TasksRuntime) window.TasksRuntime",
    );
    require_text(&listeners, "var tasksWindow = getTasksWindow();", "setup resolves current window");
    require_text(&listeners, "if (!tasksWindow) return;", "setup no-op before window exists");
    let keyboard = span(
        &progress_raw,
        "function setupKeyboardShortcuts()",
        "\nfunction selectTask(taskId) {",
    );
    require_text(
        &keyboard,
        "if (tasksWindow && tasksBindOnce(tasksWindow, \"keydown\")) {",
        "keyboard shortcut registration guarded",
    );
}

#[test]
fn tasks_reinit_shipped_wiring_size_ceilings_and_guard_registration() {
    let html = read(HTML);
    let state_at = html.find("/suite/tasks/tasks-scoped-state.js");
    let progress_at = html.find("/suite/tasks/tasks-scoped-progress.js");
    let order_ok = match (state_at, progress_at) {
        (Some(state), Some(progress)) => state < progress,
        _ => false,
    };
    assert!(order_ok, "tasks.html loads state before listener module");
    assert_eq!(
        count_matches(&html, "/suite/tasks/tasks-scoped-state.js"),
        1,
        "tasks.html must not inject state script twice"
    );
    for rel in [STATE, PROGRESS] {
        let src = read(rel);
        assert!(line_count(&src) < 450, "{rel} must stay under 450 lines");
        assert!(line_count(&src) > 300, "{rel} must remain a shipped module");
        forbid_match(&src, r"(?i)\bhttps?://", &format!("{rel} external CDN"));
    }
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/87_tasks_reinit_idempotence\")",
        "guard 87 required by runner",
    );
}
