//! Port of botui/ui/suite/tests/webtest-sheet-conditional/12_conditional_static.js.

use super::support::{
    count_regex, forbid_match, forbid_text, read, require_match, require_text, suite,
};

const CONDITIONAL: &str = "sheet/js/modules-sheet-advanced/02_conditional.js";
const RENDER: &str = "sheet/js/modules-sheet-advanced/07_conditional_render.js";
const CREATE_RS: &str = "botserver/crates/botsheet/src/handlers/create.rs";
const CF_RS: &str = "botserver/crates/botsheet/src/handlers/data_ops/conditional_format.rs";

fn source_pair() -> (String, String, String) {
    let cond = suite(CONDITIONAL);
    let render = suite(RENDER);
    let both = format!("{cond}\n{render}");
    (cond, render, both)
}

#[test]
fn conditional_static_producer_uses_backend_endpoint_only() {
    let (cond, _, _) = source_pair();
    require_text(&cond, "/api/sheet/conditional-format", "backend endpoint");
    require_match(&cond, r#"method:\s*"POST""#, "POST method");
    forbid_text(&cond, "bodyInner", "producer must not write grid DOM directly");
    forbid_text(
        &cond,
        "conditional_formats",
        "producer must not mutate loaded sheet state",
    );
}

#[test]
fn conditional_static_renderer_is_read_only_over_sheet_rules() {
    let (_, render, _) = source_pair();
    require_match(&render, r"conditional_formats\s*\|\|\s*\[\]", "read-only rules list");
    require_text(&render, "window.__LOADED_SHEET", "loaded sheet source");
    forbid_match(&render, r"fetch\s*\(", "renderer must not call the network");
    forbid_text(&render, "XMLHttpRequest", "renderer must not use XHR");
    require_text(&render, "function evalRule(rule, cellValue)", "evalRule function");
    require_match(&render, r#"rule_type\s*===\s*"colorScale""#, "colorScale detection");
    require_text(&render, "between:", "between condition support");
}

#[test]
fn conditional_static_red_green_primitives_are_never_orchestrated() {
    let (cond, _, _) = source_pair();
    require_text(&cond, "#f44336", "red fill constant");
    require_text(&cond, "#4caf50", "green fill constant");
    require_match(&cond, r#"condition:\s*"<"\s*\+\s*value"#, "lower-bound condition");
    require_match(&cond, r#"condition:\s*">"\s*\+\s*value"#, "upper-bound condition");
    let red_calls = count_regex(&cond, r"highlightLessThan\s*\(", "red call count");
    let green_calls = count_regex(&cond, r"highlightGreaterThan\s*\(", "green call count");
    assert_eq!(red_calls, 1, "only the definition — no automatic lower-bound call");
    assert_eq!(green_calls, 1, "only the definition — no automatic upper-bound call");
}

#[test]
fn conditional_static_iifes_expose_only_rule_add() {
    let (cond, _, both) = source_pair();
    require_match(&cond, r"applyRule:\s*applyRule", "rule-add export");
    forbid_match(
        &both,
        r"(?i)function\s+(?:removeRule|deleteRule|editRule|updateRule|clearRules)",
        "no rule edit/remove helper",
    );
    forbid_match(
        &cond,
        r#"method:\s*"(?:DELETE|PUT|PATCH)""#,
        "no mutating verbs other than POST",
    );
}

#[test]
fn conditional_static_no_cashflow_generator_in_shipped_modules() {
    let (_, _, both) = source_pair();
    forbid_match(
        &both,
        r"(?i)cash[\s_-]?flow",
        "unexpected cash-flow orchestration in producer/renderer",
    );
    forbid_match(&both, r"(?i)forecast", "unexpected forecast orchestration");
    forbid_match(&both, r"(?i)balance", "unexpected balance-row orchestration");
    forbid_match(&both, r"(?i)month", "unexpected month-column orchestration");
    forbid_match(
        &both,
        r"(?i)function\s+(?:generate|build|compose)",
        "unexpected block generator",
    );
}

#[test]
fn conditional_static_create_and_backend_mapping_are_deferred() {
    let (cond, _, _) = source_pair();
    let create = read(CREATE_RS);
    let cf = read(CF_RS);
    require_match(&create, r"pub conditional:\s*Option<Vec<Value>>", "create accepts conditional");
    require_text(&create, "apply_inline_conditional_rules", "create inline rules call");
    require_match(
        &cf,
        r#""negative"\s*\|\s*"negatives"\s*=>\s*"<0""#,
        "backend negative maps to <0",
    );
    require_match(
        &cf,
        r#""positive"\s*\|\s*"positives"\s*=>\s*">=0""#,
        "backend positive maps to >=0",
    );
    forbid_match(
        &cond,
        r"/api/sheet/(?:create|cells)",
        "producer only posts per-rule, never composes styled create/write",
    );
}

#[test]
fn conditional_static_renderer_wrap_hooks_and_positive_mapping() {
    let (cond, render, _) = source_pair();
    let cf = read(CF_RS);
    require_match(&render, r"function wrapRender\(\)", "wrapRender function");
    require_match(&render, r"g\.render\s*=\s*function", "grid.render wrap");
    require_text(&render, "applyRules()", "reapply after render");
    require_match(&render, r"conditionalRender\s*=\s*applyRules", "SheetCore hook");
    require_match(&render, r"validateEdit\s*=\s*validateEdit", "validateEdit hook");
    require_match(
        &render,
        r"validationForCell\s*=\s*validationForCell",
        "validationForCell hook",
    );
    require_match(&cf, r">=\s*0", "backend positive maps to >=0");
    require_match(&cond, r#"condition:\s*">"\s*\+\s*value"#, "frontend primitive uses >0");
}
