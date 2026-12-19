//! Rust port of botui/ui/suite/tests/webtest-slides-chart/10_chart.js
//! (sheet range/linking assertions) plus the shipped linking module contract.

use super::chart_link_model::{
    apply_matrix, clear_link, col_index, columns_from_matrix, get_chart, linked_chart,
    link_source, mark_source_changed, new_chart, parse_range, put_chart, refresh, refresh_on_open,
    set_link, status, valid_range,
};
use super::chart_state_model::{fresh, normalize};
use super::support::{find_index, forbid_match, require_all, require_text};
use serde_json::{json, Value};

#[test]
fn col_index_maps_a1_columns_deterministically() {
    assert_eq!(col_index("A"), 1, "A must be 1");
    assert_eq!(col_index("C"), 3, "C must be 3");
    assert_eq!(col_index("AA"), 27, "AA must be 27");
    require_all(
        &link_source(),
        &[
            "var text = String(letters || \"\").toUpperCase();",
            "value = value * 26 + (text.charCodeAt(i) - 64);",
        ],
        "colIndex source contract",
    );
}

#[test]
fn parse_range_parses_sheet_bounds() {
    assert_eq!(
        parse_range("Sheet1!A1:C12"),
        Some(json!({
            "sheet": "Sheet1", "startCol": 1, "startRow": 1, "endCol": 3, "endRow": 12
        })),
        "range bounds wrong",
    );
    require_text(
        &link_source(),
        "var RANGE_RE = /^([^!]+)!([A-Z]+)(\\d+):([A-Z]+)(\\d+)$/i;",
        "range regex source",
    );
}

#[test]
fn parse_range_returns_null_for_invalid_ranges() {
    assert!(parse_range("not-a-range").is_none(), "junk did not return null");
    assert!(parse_range("Sheet1!A1").is_none(), "half range did not return null");
    require_text(&link_source(), "if (!match) return null;", "parseRange null fallback");
}

#[test]
fn valid_range_rejects_reversed_and_malformed_ranges() {
    assert!(valid_range("Sheet1!A1:C12"), "valid range rejected");
    assert!(!valid_range("Sheet1!C12:A1"), "reversed range accepted");
    assert!(!valid_range("bad"), "malformed range accepted");
    require_text(
        &link_source(),
        "return !!parsed && parsed.endCol >= parsed.startCol && parsed.endRow >= parsed.startRow;",
        "validRange bounds source",
    );
}

#[test]
fn set_link_binds_valid_sheet_range_deterministically() {
    let (state_a, a) = linked_chart("c1", "Sheet1!A1:C12", true);
    assert_eq!(a["link"]["range"], json!("Sheet1!A1:C12"), "range not bound");
    assert_eq!(a["link"]["refreshOnOpen"], json!(true), "refreshOnOpen not set");
    assert_eq!(a["link"]["stale"], json!(false), "initial stale wrong");
    assert_eq!(a["link"]["lastRefreshed"], json!(0), "initial timestamp wrong");
    let (state_b, b) = linked_chart("c1", "Sheet1!A1:C12", true);
    assert_eq!(status(&a), status(&b), "setLink() not deterministic");
    assert_eq!(get_chart(&state_a, "c1"), Some(a), "chart not stored");
    assert_eq!(get_chart(&state_b, "c1").map(|c| status(&c)), Some(status(&b)), "stored status not deterministic");
}

#[test]
fn set_link_returns_null_for_invalid_range() {
    let mut state = fresh();
    new_chart(&mut state, "c1", 0, &["Q1"], false);
    let before = get_chart(&state, "c1");
    assert!(set_link(&mut state, "c1", "not-a-range", true).is_none(), "invalid range accepted");
    assert_eq!(get_chart(&state, "c1"), before, "invalid range mutated the chart");
    let chart = get_chart(&state, "c1").unwrap_or(Value::Null);
    assert_eq!(chart["link"]["range"], json!(""), "invalid range mutated link range");
}

#[test]
fn mark_source_changed_stales_and_refresh_clears_with_timestamp() {
    let (mut state, _) = linked_chart("c1", "Sheet1!A1:C12", true);
    mark_source_changed(&mut state, "c1");
    assert_eq!(get_chart(&state, "c1").map(|c| c["link"]["stale"].clone()), Some(json!(true)), "source change did not mark stale");
    let result = refresh(&mut state, "c1", Some(12345.0), 99999.0).unwrap_or(Value::Null);
    assert_eq!(result["lastRefreshed"], json!(12345), "refresh result timestamp wrong");
    assert_eq!(result["stale"], json!(false), "refresh result stale wrong");
    let stored = get_chart(&state, "c1").unwrap_or(Value::Null);
    let stored_status = status(&stored);
    assert_eq!(stored_status["stale"], json!(false), "stored stale wrong");
    assert_eq!(stored_status["lastRefreshed"], json!(12345), "stored timestamp wrong");
}

#[test]
fn columns_from_matrix_binds_sheet_matrix_deterministically() {
    let matrix = json!([["Category", "Revenue", "Margin"], ["Q1", 10, 2], ["Q2", 20, 4]]);
    let a = columns_from_matrix(Some(&matrix), true);
    let b = columns_from_matrix(Some(&matrix), true);
    assert_eq!(a, b, "matrix binding not deterministic");
    assert_eq!(a["categories"], json!(["Q1", "Q2"]), "categories wrong");
    let series = a["series"].as_array().cloned().unwrap_or_default();
    assert_eq!(series.len(), 2, "expected two series");
    assert_eq!(series[0]["name"], json!("Revenue"), "first series name wrong");
    assert_eq!(series[1]["name"], json!("Margin"), "second series name wrong");
    assert_eq!(series[0]["values"], json!([10, 20]), "series values wrong");
}

#[test]
fn columns_from_matrix_handles_empty_and_missing_input() {
    assert_eq!(
        columns_from_matrix(Some(&json!([])), true),
        json!({ "categories": [], "series": [] }),
        "empty matrix wrong",
    );
    assert_eq!(
        columns_from_matrix(None, true),
        json!({ "categories": [], "series": [] }),
        "null matrix wrong",
    );
    let no_header = columns_from_matrix(Some(&json!([["Q1", 10], ["Q2", 20]])), false);
    assert_eq!(no_header["categories"], json!(["Q1", "Q2"]), "headerless categories wrong");
    assert_eq!(no_header["series"][0]["name"], json!("Column 1"), "headerless series name wrong");
}

#[test]
fn apply_matrix_refreshes_with_explicit_timestamp_and_preserves_overrides() {
    let mut state = fresh();
    new_chart(&mut state, "c1", 0, &["old"], true);
    {
        let existing = get_chart(&state, "c1").unwrap_or(Value::Null);
        let patch = json!({
            "series": [{
                "id": "s1",
                "color": "#abcdef",
                "axis": "secondary"
            }]
        });
        let mut merged = existing.as_object().cloned().unwrap_or_default();
        if let Some(patch_map) = patch.as_object() {
            for (key, value) in patch_map {
                merged.insert(key.clone(), value.clone());
            }
        }
        put_chart(&mut state, normalize(&Value::Object(merged)));
    }
    set_link(&mut state, "c1", "Sheet1!A1:C12", true);
    mark_source_changed(&mut state, "c1");
    let matrix = json!([["Category", "Revenue", "Margin"], ["Q1", 10, 2], ["Q2", 20, 4]]);
    let result = apply_matrix(&mut state, "c1", &matrix, true, Some(999.0), 0.0).unwrap_or(Value::Null);
    assert_eq!(result["categories"], json!(["Q1", "Q2"]), "categories not refreshed");
    assert_eq!(result["lastRefreshed"], json!(999), "refresh timestamp wrong");
    assert_eq!(result["stale"], json!(false), "refresh stale wrong");
    assert_eq!(result["series"][0]["color"], json!("#abcdef"), "series color override lost");
    assert_eq!(result["series"][0]["axis"], json!("secondary"), "series axis override lost");
    let stored = get_chart(&state, "c1").unwrap_or(Value::Null);
    assert_eq!(status(&stored)["lastRefreshed"], json!(999), "stored timestamp wrong");
    assert_eq!(status(&stored)["stale"], json!(false), "stored stale wrong");
}

#[test]
fn status_and_clear_link_reflect_binding() {
    let (mut state, _) = linked_chart("c1", "Sheet1!A1:C12", true);
    let current = get_chart(&state, "c1").unwrap_or(Value::Null);
    let current_status = status(&current);
    assert_eq!(current_status["linked"], json!(true), "linked status wrong");
    assert_eq!(current_status["range"], json!("Sheet1!A1:C12"), "range status wrong");
    assert!(clear_link(&mut state, "c1").is_some(), "clearLink failed");
    let cleared = get_chart(&state, "c1").unwrap_or(Value::Null);
    let cleared_status = status(&cleared);
    assert_eq!(cleared_status["linked"], json!(false), "clearLink did not unbind");
    assert_eq!(cleared_status["range"], json!(""), "clearLink range not cleared");
}

#[test]
fn refresh_on_open_refreshes_only_opted_in_charts() {
    let mut state = fresh();
    new_chart(&mut state, "c1", 0, &["Q1"], false);
    new_chart(&mut state, "c2", 0, &["Q2"], false);
    set_link(&mut state, "c1", "Sheet1!A1:C12", true);
    set_link(&mut state, "c2", "Sheet2!A1:B5", false);
    assert_eq!(refresh_on_open(&mut state, 500.0), vec!["c1".to_string()], "wrong charts refreshed on open");
    require_text(
        &link_source(),
        "if (chart.link.range && chart.link.refreshOnOpen) {",
        "refreshOnOpen eligibility source",
    );
}

#[test]
fn apply_matrix_ignores_malformed_stored_range() {
    let mut state = fresh();
    let def = normalize(&json!({
        "id": "badlink", "categories": ["A"],
        "series": [{ "id": "s1", "values": [1] }],
        "link": { "range": "not-a-range" }
    }));
    put_chart(&mut state, def);
    let before = get_chart(&state, "badlink");
    let matrix = json!([["Cat", "Val"], ["Q1", 5]]);
    let result = apply_matrix(&mut state, "badlink", &matrix, true, Some(77.0), 0.0);
    assert!(result.is_none(), "malformed range must not be applied");
    assert_eq!(get_chart(&state, "badlink"), before, "chart mutated by invalid applyMatrix");
    let at_bounds = find_index(&link_source(), "if (!existing || !L.validRange(existing.link.range)) return null;", "applyMatrix guard");
    assert!(at_bounds > 0, "applyMatrix range guard present");
}

#[test]
fn static_linking_module_contains_no_real_sheet_fetch_primitive() {
    let source = link_source();
    forbid_match(&source, r"\bfetch\s*\(|XMLHttpRequest", "linking module unexpectedly performs a real network fetch");
}
