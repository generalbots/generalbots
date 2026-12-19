//! Port of botui/ui/suite/tests/webtest-sheet-conditional/10_conditional.js.
//! Models the selection-bounded POST payloads produced by
//! sheet/js/modules-sheet-advanced/02_conditional.js.

use super::support::{require_match, require_text, suite};
use serde_json::{json, Value};

const CONDITIONAL: &str = "sheet/js/modules-sheet-advanced/02_conditional.js";

#[derive(Clone, Copy, Debug)]
struct Selection {
    start_row: i64,
    start_col: i64,
    end_row: i64,
    end_col: i64,
}

#[derive(Clone, Debug, Default)]
struct RuleInput {
    rule_type: Option<String>,
    condition: Option<String>,
    style: Option<Value>,
}

#[derive(Clone, Debug)]
struct Request {
    url: String,
    method: String,
    content_type: String,
    payload: Value,
    body: String,
}

fn apply_rule(
    selection: Option<Selection>,
    sheet_id: &str,
    worksheet_index: i64,
    rule: &RuleInput,
) -> Option<Request> {
    let sel = match selection {
        Some(sel) => sel,
        None => return None,
    };
    let rule_type = match &rule.rule_type {
        Some(value) => value.clone(),
        None => "cellValue".to_string(),
    };
    let condition = match &rule.condition {
        Some(value) => value.clone(),
        None => ">0".to_string(),
    };
    let style = match &rule.style {
        Some(value) => value.clone(),
        None => json!({ "background": "#ffeb3b", "color": "#000000" }),
    };
    let payload = json!({
        "sheet_id": sheet_id,
        "worksheet_index": worksheet_index,
        "start_row": sel.start_row,
        "start_col": sel.start_col,
        "end_row": sel.end_row,
        "end_col": sel.end_col,
        "rule_type": rule_type,
        "condition": condition,
        "style": style,
    });
    let body = match serde_json::to_string(&payload) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "payload serialization failed: {error}");
            String::new()
        }
    };
    Some(Request {
        url: "/api/sheet/conditional-format".to_string(),
        method: "POST".to_string(),
        content_type: "application/json".to_string(),
        payload,
        body,
    })
}

fn highlight_greater_than(value: i64) -> RuleInput {
    RuleInput {
        condition: Some(format!(">{value}")),
        style: Some(json!({ "background": "#4caf50", "color": "#ffffff" })),
        ..RuleInput::default()
    }
}

fn highlight_less_than(value: i64) -> RuleInput {
    RuleInput {
        condition: Some(format!("<{value}")),
        style: Some(json!({ "background": "#f44336", "color": "#ffffff" })),
        ..RuleInput::default()
    }
}

fn highlight_duplicates() -> RuleInput {
    RuleInput {
        rule_type: Some("duplicates".to_string()),
        condition: Some("countif".to_string()),
        style: Some(json!({ "background": "#ff9800", "color": "#000000" })),
    }
}

fn color_scale(min_color: Option<&str>, max_color: Option<&str>) -> RuleInput {
    let background = match min_color {
        Some(color) => color.to_string(),
        None => "#fff3cd".to_string(),
    };
    let gradient_max = match max_color {
        Some(color) => color.to_string(),
        None => "#c8e6c9".to_string(),
    };
    RuleInput {
        rule_type: Some("colorScale".to_string()),
        condition: Some("min:max".to_string()),
        style: Some(json!({
            "background": background,
            "color": "#000000",
            "gradient_max": gradient_max,
        })),
    }
}

fn highlight_between(lower: i64, upper: i64) -> RuleInput {
    RuleInput {
        rule_type: Some("between".to_string()),
        condition: Some(format!("between:{lower}:{upper}")),
        style: Some(json!({ "background": "#2196f3", "color": "#ffffff" })),
    }
}

fn map_response(response: &Result<Value, ()>) -> Value {
    match response {
        Ok(value) => {
            if value.get("success") == Some(&Value::Bool(false)) {
                value.clone()
            } else {
                json!({ "success": true })
            }
        }
        Err(_) => Value::Null,
    }
}

fn selection() -> Selection {
    Selection {
        start_row: 1,
        start_col: 0,
        end_row: 5,
        end_col: 11,
    }
}

#[test]
fn conditional_producer_static_contract_matches_module() {
    let src = suite(CONDITIONAL);
    for token in [
        "window.SheetConditional = {",
        "applyRule: applyRule,",
        "highlightGreaterThan: highlightGreaterThan,",
        "highlightLessThan: highlightLessThan,",
        "highlightBetween: highlightBetween,",
        "highlightDuplicates: highlightDuplicates,",
        "colorScale: colorScale,",
        "if (!sel) return Promise.resolve(null);",
        "fetch(\"/api/sheet/conditional-format\", {",
        "method: \"POST\",",
        "headers: { \"Content-Type\": \"application/json\" },",
        "body: JSON.stringify(payload),",
        "j.success !== false ? { success: true } : j;",
        ".catch(function () { return null; });",
    ] {
        require_text(&src, token, "conditional producer contract");
    }
    require_match(&src, r#"condition: ">" \+ value"#, "green primitive condition");
    require_match(&src, r#"condition: "<" \+ value"#, "red primitive condition");
}

#[test]
fn conditional_apply_rule_posts_selection_bounded_payload() {
    let request = match apply_rule(
        Some(selection()),
        "sheet-cashflow-2026",
        2,
        &RuleInput {
            rule_type: Some("cellValue".to_string()),
            condition: Some("<0".to_string()),
            style: Some(json!({ "background": "#f44336", "color": "#ffffff" })),
        },
    ) {
        Some(request) => request,
        None => {
            assert!(false, "expected a conditional-format request");
            return;
        }
    };
    assert_eq!(request.url, "/api/sheet/conditional-format");
    assert_eq!(request.method, "POST");
    assert_eq!(request.content_type, "application/json");
    assert_eq!(
        request.payload,
        json!({
            "sheet_id": "sheet-cashflow-2026",
            "worksheet_index": 2,
            "start_row": 1,
            "start_col": 0,
            "end_row": 5,
            "end_col": 11,
            "rule_type": "cellValue",
            "condition": "<0",
            "style": { "background": "#f44336", "color": "#ffffff" },
        })
    );
}

#[test]
fn conditional_apply_rule_defaults_and_no_selection_match_js() {
    let defaults = match apply_rule(Some(selection()), "sheet-cashflow-2026", 0, &RuleInput::default())
    {
        Some(request) => request,
        None => {
            assert!(false, "expected default rule request");
            return;
        }
    };
    assert_eq!(defaults.payload["rule_type"], json!("cellValue"));
    assert_eq!(defaults.payload["condition"], json!(">0"));
    assert_eq!(
        defaults.payload["style"],
        json!({ "background": "#ffeb3b", "color": "#000000" })
    );
    assert_eq!(defaults.payload["worksheet_index"], json!(0));

    assert!(apply_rule(None, "sheet-cashflow-2026", 0, &RuleInput::default()).is_none());
    assert_eq!(map_response(&Err(())), Value::Null);
    assert_eq!(
        map_response(&Ok(json!({ "success": false, "error": "<denied>" }))),
        json!({ "success": false, "error": "<denied>" })
    );
    assert_eq!(
        map_response(&Ok(json!({ "success": true }))),
        json!({ "success": true })
    );
}

#[test]
fn conditional_quick_actions_build_documented_rules() {
    let sel = Some(selection());
    let green = match apply_rule(sel, "sheet-cashflow-2026", 0, &highlight_greater_than(0)) {
        Some(request) => request,
        None => {
            assert!(false, "missing green rule");
            return;
        }
    };
    assert_eq!(green.payload["condition"], json!(">0"));
    assert_eq!(green.payload["style"]["background"], json!("#4caf50"));
    assert_eq!(green.payload["style"]["color"], json!("#ffffff"));

    let red = match apply_rule(sel, "sheet-cashflow-2026", 0, &highlight_less_than(0)) {
        Some(request) => request,
        None => {
            assert!(false, "missing red rule");
            return;
        }
    };
    assert_eq!(red.payload["condition"], json!("<0"));
    assert_eq!(red.payload["style"]["background"], json!("#f44336"));
    assert_eq!(red.payload["style"]["color"], json!("#ffffff"));

    let dup = match apply_rule(sel, "sheet-cashflow-2026", 0, &highlight_duplicates()) {
        Some(request) => request,
        None => {
            assert!(false, "missing duplicates rule");
            return;
        }
    };
    assert_eq!(dup.payload["rule_type"], json!("duplicates"));
    assert_eq!(dup.payload["condition"], json!("countif"));
    assert_eq!(dup.payload["style"]["background"], json!("#ff9800"));
    assert_eq!(dup.payload["style"]["color"], json!("#000000"));

    let scale = match apply_rule(sel, "sheet-cashflow-2026", 0, &color_scale(None, None)) {
        Some(request) => request,
        None => {
            assert!(false, "missing color scale rule");
            return;
        }
    };
    assert_eq!(scale.payload["rule_type"], json!("colorScale"));
    assert_eq!(scale.payload["condition"], json!("min:max"));
    assert_eq!(scale.payload["style"]["background"], json!("#fff3cd"));
    assert_eq!(scale.payload["style"]["gradient_max"], json!("#c8e6c9"));

    let custom = match apply_rule(
        sel,
        "sheet-cashflow-2026",
        0,
        &color_scale(Some("<min>"), Some("<max>")),
    ) {
        Some(request) => request,
        None => {
            assert!(false, "missing custom color scale rule");
            return;
        }
    };
    assert_eq!(custom.payload["style"]["background"], json!("<min>"));
    assert_eq!(custom.payload["style"]["gradient_max"], json!("<max>"));

    let between = match apply_rule(sel, "sheet-cashflow-2026", 0, &highlight_between(1, 5)) {
        Some(request) => request,
        None => {
            assert!(false, "missing between rule");
            return;
        }
    };
    assert_eq!(between.payload["condition"], json!("between:1:5"));
    match between.payload["condition"].as_str() {
        Some(text) => assert!(text.starts_with("between:")),
        None => assert!(false, "condition must be a string"),
    }
}

#[test]
fn conditional_identical_inputs_serialize_byte_identically() {
    let sel = Some(selection());
    let first = apply_rule(sel, "sheet-cashflow-2026", 0, &highlight_less_than(0));
    let second = apply_rule(sel, "sheet-cashflow-2026", 0, &highlight_less_than(0));
    match (first, second) {
        (Some(a), Some(b)) => assert_eq!(a.body, b.body),
        _ => assert!(false, "both requests must be produced"),
    }
}
