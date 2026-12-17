use super::support::{
    code_only_lines, count_matches, forbid_text, line_count, read, require_match, require_text,
    span,
};
use regex::Regex;

const ATTENDANT: &str = "botui/ui/suite/attendant/attendant-events/01_init_queue.js";
const RENDER: &str = "botui/ui/suite/js/window-manager/07_status_b_render.js";
const EVENTS: &str = "botui/ui/suite/js/window-manager/07_status_c_events.js";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const GUARD: &str = "botui/ui/suite/tests/webtest-office-fidelity/86_sweep_null_dropdown_resolve.js";

#[test]
fn sweep86_outside_click_null_checks_dropdown() {
    let src = code_only_lines(&read(ATTENDANT));
    assert_eq!(
        count_matches(&src, "document.addEventListener(\"click\","),
        1,
        "exactly one document-level click handler installed"
    );
    let handler = span(
        &src,
        "document.addEventListener(\"click\", (event) => {",
        "\n    });",
    );
    assert!(
        handler.len() > 200,
        "non-vacuity: click handler body must be substantial, got {}",
        handler.len()
    );
    require_match(
        &handler,
        r#"\bdocument\s*\.\s*getElementById\(\s*"statusDropdown"\s*\)"#,
        "dropdown looked up by id inside handler",
    );
    require_match(
        &handler,
        r"\bif\s*\(\s*dropdown\s*\)",
        "lookup result null-checked before member access",
    );
    require_match(
        &handler,
        r#"\bdropdown\s*\.\s*classList\s*\.\s*remove\(\s*"show"\s*\)"#,
        "existing hide behaviour preserved",
    );
    let at_lookup = handler.find("getElementById(\"statusDropdown\")");
    let at_guard = handler.find("if (dropdown)");
    let at_remove = handler.find("classList.remove(\"show\")");
    let order_ok = match (at_lookup, at_guard, at_remove) {
        (Some(lookup), Some(guard), Some(remove)) => guard > lookup && remove > guard,
        _ => false,
    };
    assert!(order_ok, "order must be lookup -> null-check -> classList.remove");

    let flat: String = handler.chars().filter(|ch| !ch.is_whitespace()).collect();
    forbid_text(
        &flat,
        "getElementById(\"statusDropdown\").classList",
        "no direct getElementById(...).classList dereference",
    );
    assert_eq!(
        count_matches(&flat, "getElementById(\"statusDropdown\")"),
        1,
        "dropdown looked up exactly once"
    );
}

#[test]
fn sweep86_resolve_target_defined_once_and_imported_by_events() {
    let render = code_only_lines(&read(RENDER));
    assert_eq!(
        count_matches(&render, "function resolveTarget(target) {"),
        1,
        "exactly one resolveTarget definition"
    );
    require_match(
        &render,
        r"\b_I\s*\.\s*resolveTarget\s*=\s*resolveTarget\s*;",
        "resolveTarget exported on __GBStatusInternal",
    );
    let func = span(
        &render,
        "function resolveTarget(target) {",
        "\n  _I.renderStatus = renderStatus;",
    );
    assert!(
        func.len() > 250,
        "non-vacuity: resolveTarget body must be substantial, got {}",
        func.len()
    );
    require_text(&func, "return document.querySelector(target);", "string selectors resolved");
    require_text(&func, "if (target.nodeType === 1) return target;", "element targets accepted");

    let events = code_only_lines(&read(EVENTS));
    require_match(
        &events,
        r"\bvar\s+resolveTarget\s*=\s*_I\s*\.\s*resolveTarget\s*;",
        "events module consumes shared helper",
    );
    assert_eq!(
        count_matches(&events, "function resolveTarget("),
        0,
        "no duplicate resolveTarget definition in events"
    );
    let register = span(
        &events,
        "function registerHelp(target, key, text) {",
        "function refreshHelp(root) {",
    );
    assert_eq!(
        count_matches(&register, "resolveTarget("),
        1,
        "registerHelp calls imported helper exactly once"
    );
    require_text(&register, "var el = resolveTarget(target);", "registerHelp resolves target first");
    require_text(&register, "if (!el) return null;", "unresolved target handled without throwing");
}

#[test]
fn sweep86_guard_registered_and_sources_focused() {
    for rel in [ATTENDANT, RENDER, EVENTS] {
        let src = read(rel);
        assert!(
            line_count(&src) < 450,
            "{rel} must stay under 450 lines"
        );
        assert!(src.len() > 500, "{rel} must remain a shipped module");
    }
    let guard_src = read(GUARD);
    assert!(
        line_count(&guard_src) < 450,
        "guard must stay under 450 lines"
    );
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/86_sweep_null_dropdown_resolve\")",
        "guard 86 registered in runner",
    );
    let hook_rx = match Regex::new(r"=\s*process\.env\.GB_SWEEP86_PROBE_ROOT") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad hook regex: {error}");
            return;
        }
    };
    assert_eq!(
        hook_rx.find_iter(&guard_src).count(),
        1,
        "guard exposes exactly one probe-root hook"
    );
}
