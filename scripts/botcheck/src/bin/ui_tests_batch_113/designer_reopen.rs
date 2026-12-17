use super::support::{
    code_only, count_matches, find_index, forbid_match, forbid_text, line_count, read,
    require_text,
};

const STATE: &str = "botui/ui/suite/designer-inline-state.js";
const NODES: &str = "botui/ui/suite/designer-inline-nodes.js";
const CONTEXT: &str = "botui/ui/suite/designer-inline-context-menu.js";
const SEARCH: &str = "botui/ui/suite/designer-inline-search.js";
const HTML: &str = "botui/ui/suite/designer.html";
const RUNNER: &str = "botui/ui/suite/tests/webtest-office-fidelity.js";
const FILES: [&str; 4] = [STATE, NODES, CONTEXT, SEARCH];

#[test]
fn designer_reopen_no_top_level_const_or_let_can_collide() {
    for rel in FILES {
        let src = code_only(&read(rel));
        assert!(
            line_count(&src) > 100,
            "non-vacuity: {rel} is no longer a shipped module"
        );
        forbid_match(
            &src,
            r"(?m)^(?:const|let)\s",
            &format!("{rel} top-level const/let"),
        );
        forbid_text(
            &src,
            "const GBDesignerState",
            &format!("{rel} redeclares the state namespace"),
        );
        forbid_text(
            &src,
            "const state",
            &format!("{rel} redeclares a global state"),
        );
    }
    let state = code_only(&read(STATE));
    require_text(
        &state,
        "if (!window.GBDesignerState) {",
        "state namespace creation is guarded",
    );
    require_text(
        &state,
        "var GBDesignerState = window.GBDesignerState;",
        "alias is a re-declarable var",
    );
    require_text(
        &state,
        "if (!window.GBDesignerTemplates) {",
        "node template creation is guarded",
    );
    require_text(
        &state,
        "var GBDesignerTemplates = window.GBDesignerTemplates;",
        "template alias is a var",
    );
}

#[test]
fn designer_reopen_init_is_published_by_owner_and_called_via_window() {
    let state = code_only(&read(STATE));
    let search = code_only(&read(SEARCH));
    require_text(
        &state,
        "function initDesigner()",
        "initializer is defined in the state module",
    );
    require_text(
        &state,
        "window.initDesigner = initDesigner;",
        "owner publishes the initializer",
    );
    let defined_at = find_index(&state, "function initDesigner()", "initDesigner definition");
    let published_at = find_index(
        &state,
        "window.initDesigner = initDesigner;",
        "initDesigner publication",
    );
    assert!(published_at > defined_at, "publication follows definition");

    require_text(
        &search,
        "function gbDesignerBoot()",
        "bootstrap uses a guarded wrapper",
    );
    require_text(
        &search,
        "typeof window.initDesigner === 'function'",
        "bootstrap gates on publication",
    );
    require_text(
        &search,
        "window.initDesigner();",
        "bootstrap calls the published function",
    );
    forbid_text(
        &search,
        "DOMContentLoaded, initDesigner",
        "no bare identifier on DOMContentLoaded",
    );
    forbid_text(
        &search,
        "\n            initDesigner();",
        "no bare identifier in the ready branch",
    );
    require_text(
        &search,
        "__gbDesignerDomReadyBound",
        "DOM-ready listener is bound once",
    );
}

#[test]
fn designer_reopen_size_reads_are_guarded_and_listeners_bind_once() {
    let state = code_only(&read(STATE));
    let context = code_only(&read(CONTEXT));
    require_text(
        &state,
        "function gbDesignerNodeCount()",
        "a guarded node-count accessor exists",
    );
    require_text(
        &state,
        "window.gbDesignerNodeCount = gbDesignerNodeCount;",
        "accessor is published",
    );
    require_text(
        &state,
        "window.GBDesignerState.nodes.size",
        "accessor reads size off the namespace",
    );
    forbid_text(
        &context,
        "GBDesignerState.nodes.size",
        "no bare .size dereference in the UI module",
    );
    require_text(
        &context,
        "window.gbDesignerNodeCount()",
        "status bar uses the guarded accessor",
    );
    require_text(
        &context,
        "__gbDesignerKeysBound",
        "document keydown listener is bound once",
    );
    require_text(
        &state,
        "__gbDesignerSwapBound",
        "htmx:afterSwap listener is bound once",
    );
}

#[test]
fn designer_reopen_shipped_wiring_size_ceiling_and_runner() {
    let html = read(HTML);
    let order = [
        "/suite/designer-inline-state.js",
        "/suite/designer-inline-nodes.js",
        "/suite/designer-inline-context-menu.js",
        "/suite/designer-inline-search.js",
    ];
    let mut positions: Vec<usize> = Vec::new();
    for url in order {
        let at = find_index(&html, url, "designer.html injection");
        positions.push(at);
        assert_eq!(
            count_matches(&html, url),
            1,
            "{url} must be injected exactly once"
        );
    }
    for pair in positions.windows(2) {
        assert!(
            pair[0] < pair[1],
            "designer.html must load state -> nodes -> context -> search in order"
        );
    }
    for rel in FILES {
        let src = read(rel);
        assert!(
            line_count(&src) <= 450,
            "{rel} exceeds the 450-line ceiling"
        );
        forbid_match(
            &src,
            r"(?i)\bhttps?://",
            &format!("{rel} external CDN"),
        );
    }
    let runner = read(RUNNER);
    require_text(
        &runner,
        "require(\"./webtest-office-fidelity/96_designer_reopen\")",
        "this guard must be registered in the fidelity runner",
    );
}
