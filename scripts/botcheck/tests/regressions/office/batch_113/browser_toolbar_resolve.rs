use super::support::{
    count_matches, find_index, forbid_text, read, require_match, require_text, span,
};

const BROWSER: &str = "botui/ui/suite/browser/browser-inline.js";
const CONTROLS: &str = "botui/ui/suite/browser/browser-controls.js";
const BROWSER_HTML: &str = "botui/ui/suite/browser/browser.html";
const RENDER: &str = "botui/ui/suite/js/window-manager/07_status_b_render.js";
const EVENTS: &str = "botui/ui/suite/js/window-manager/07_status_c_events.js";
const VM_TABS: &str = "botui/ui/suite/browser/vm-tabs.js";
const DESKTOP_VM_TABS: &str = "botui/ui/suite/desktop/vm-tabs.js";
const SHELL: &str = "botui/ui/suite/desktop.html";

#[test]
fn browser_toolbar_publishes_hover_help_through_gbstatus_on_open() {
    let inline = read(BROWSER);
    assert!(
        inline.len() > 12000,
        "non-vacuity: browser-inline.js is the shipped module, not a stub"
    );
    let controls = read(CONTROLS);
    require_text(
        &controls,
        "if (window.GBStatus && typeof window.GBStatus.registerHelp === \"function\") {",
        "the hover-help loop is gated on the shared status contract",
    );
    require_text(
        &controls,
        "window.GBStatus.registerHelp(element, control.help);",
        "each toolbar control is registered through GBStatus.registerHelp",
    );
    require_text(
        &controls,
        "control(\"btn-refresh\"",
        "the Refresh control from the reproduction steps is covered",
    );
    require_text(
        &controls,
        "browser-help-reload",
        "the Refresh helper key ships with the control",
    );
    require_text(
        &controls,
        "Reload or stop the current page",
        "the Refresh control help text is non-empty",
    );
    require_text(
        &controls,
        "control(\"browser-url\"",
        "the address bar navigation control is covered",
    );
    require_text(
        &controls,
        "browser-help-url",
        "the address bar helper key ships with the control",
    );
    require_text(
        &controls,
        "Enter a URL or search the web",
        "the address bar help text ships with the control",
    );
    assert_eq!(
        count_matches(&controls, "window.GBStatus.registerHelp("),
        1,
        "the toolbar uses one canonical registerHelp call"
    );
    let html = read(BROWSER_HTML);
    let inline_at = find_index(
        &html,
        "/suite/browser/browser-inline.js",
        "browser.html inline module",
    );
    let controls_at = find_index(
        &html,
        "/suite/browser/browser-controls.js",
        "browser.html controls module",
    );
    assert!(
        inline_at < controls_at,
        "browser-controls.js loads after browser-inline.js"
    );
}

#[test]
fn resolve_target_is_exported_once_and_consumed_by_events_module() {
    let render = read(RENDER);
    let events = read(EVENTS);
    assert_eq!(
        count_matches(&render, "function resolveTarget(target) {"),
        1,
        "exactly one resolveTarget definition, in the render module"
    );
    require_text(
        &render,
        "_I.resolveTarget = resolveTarget;",
        "the helper is exported on __GBStatusInternal",
    );
    require_match(
        &events,
        r"\bvar\s+resolveTarget\s*=\s*_I\s*\.\s*resolveTarget\s*;",
        "the events module imports the shared helper",
    );
    assert_eq!(
        count_matches(&events, "function resolveTarget("),
        0,
        "no duplicate resolveTarget definition in the events module"
    );
    let body = span(
        &events,
        "function registerHelp(target, key, text) {",
        "function refreshHelp(root) {",
        "registerHelp body",
    );
    require_text(
        body,
        "var el = resolveTarget(target);",
        "registerHelp resolves its target through the imported binding",
    );
    require_text(body, "if (!el) return null;", "an unresolved target fails closed");
}

#[test]
fn desktop_shell_loads_status_modules_before_browser_fragment() {
    let shell = read(SHELL);
    let core = find_index(&shell, "07_status_a_core.js", "desktop shell status core");
    let render = find_index(
        &shell,
        "07_status_b_render.js",
        "desktop shell status render",
    );
    let events = find_index(
        &shell,
        "07_status_c_events.js",
        "desktop shell status events",
    );
    assert!(
        render > core && events > render,
        "status a_core -> b_render -> c_events load in dependency order"
    );
}

#[test]
fn vm_tabs_401_fix_is_still_present() {
    let app = read(VM_TABS);
    let desktop = read(DESKTOP_VM_TABS);
    require_text(
        &app,
        "function hasSession()",
        "app poller uses the canonical session predicate",
    );
    require_text(
        &app,
        "function browserAppActive()",
        "app poller re-checks its owning window",
    );
    require_text(
        &app,
        "if (!hasSession()) return Promise.resolve(null);",
        "no session means no tabs fetch",
    );
    forbid_text(
        &app,
        "return DEFAULT_VM;",
        "the old unconditional default VM fallback is gone",
    );
    forbid_text(
        &app,
        "setInterval(loadTabs, POLL_MS)",
        "no raw interval survives window close",
    );
    require_text(
        &app,
        "GBAppLifecycle.interval",
        "the poller is lifecycle-owned",
    );
    require_text(
        &desktop,
        "function hasSession()",
        "desktop twin uses the same session predicate",
    );
    require_text(
        &desktop,
        "!hasSession()) return Promise.resolve(null);",
        "desktop twin drops unauthenticated tabs fetches",
    );
}
