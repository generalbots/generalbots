//! Rust port of botui/ui/suite/tests/webtest-slides-chart/10_chart.js
//! (state/normalization/serialization assertions).
//! The original executes shipped JS in a Node vm sandbox; this port pins the
//! source contract and mirrors the pure helpers in Rust. VM execution is a
//! reported runtime gap.

use super::chart_state_model::{
    create_in, deserialize, for_slide, fresh, get, js_num, list, normalize, num_float,
    self_check, serialize, state_source, verify_round_trip, TYPES,
};
use super::support::{require_all, require_text, suite};
use serde_json::{json, Value};

#[test]
fn namespace_exposes_state_style_and_link_surfaces() {
    let source = state_source();
    let style = suite("slides/modules/76_charts_style.js");
    let link = suite("slides/modules/80_charts_linking.js");
    require_all(
        &source,
        &[
            "var C = (window.GBSlidesCharts = window.GBSlidesCharts || {});",
            "function fresh() { return { version: 1, charts: {}, order: [] }; }",
            "C.fresh = fresh;",
            "function num(value, fallback) {",
            "C.num = num;",
        ],
        "chart state namespace",
    );
    require_text(&style, "var S = (C.style = C.style || {});", "style surface");
    require_text(&link, "var L = (C.link = C.link || {});", "link surface");
    assert!(TYPES.contains(&"combo"), "combo type present in model");
}

#[test]
fn fresh_is_deterministic_version_charts_order_shape() {
    let a = fresh();
    let b = fresh();
    assert_eq!(a.get("version").and_then(|v| v.as_i64()), Some(1), "version must be 1");
    assert!(a.get("charts").map(|v| v.is_object()).unwrap_or(false), "charts must be an object");
    let order = a.get("order").and_then(|v| v.as_array());
    assert!(order.map(|items| items.is_empty()).unwrap_or(false), "order must be an empty array");
    let empty_charts = a.get("charts").and_then(|v| v.as_object()).map(|m| m.is_empty());
    assert_eq!(empty_charts, Some(true), "charts must start empty");
    assert_eq!(a, b, "fresh() is not deterministic");
    require_text(
        &state_source(),
        "function fresh() { return { version: 1, charts: {}, order: [] }; }",
        "fresh shape source",
    );
}

#[test]
fn num_returns_finite_values_and_falls_back_for_nan_infinity_junk() {
    let source = state_source();
    require_all(
        &source,
        &[
            "var n = Number(value);",
            "return isFinite(n) ? n : fallback;",
        ],
        "num coercion contract",
    );
    assert_eq!(js_num(Some(&json!(5)), 9.0), 5.0, "finite number not preserved");
    assert_eq!(js_num(Some(&json!("3")), 9.0), 3.0, "numeric string not coerced");
    assert_eq!(num_float(f64::NAN, 9.0), 9.0, "NaN did not fall back");
    assert_eq!(num_float(f64::INFINITY, 9.0), 9.0, "Infinity did not fall back");
    assert_eq!(num_float(f64::NEG_INFINITY, 9.0), 9.0, "-Infinity did not fall back");
    assert_eq!(js_num(Some(&json!("junk")), 9.0), 9.0, "junk did not fall back");
    assert_eq!(js_num(None, 9.0), 9.0, "undefined did not fall back");
}

#[test]
fn num_null_is_a_finite_zero() {
    let value = js_num(Some(&Value::Null), 9.0);
    assert!(value == 0.0, "expected finite 0 for null, got {value}");
    require_text(
        &state_source(),
        "function num(value, fallback) {",
        "num null coercion happens through Number(null)",
    );
}

#[test]
fn num_is_deterministic_across_repeated_calls() {
    assert_eq!(js_num(Some(&json!("2.5")), 0.0), js_num(Some(&json!("2.5")), 0.0), "num() not deterministic");
}

#[test]
fn str_array_coerces_null_undefined_to_empty_string() {
    let categories = normalize(&json!({ "categories": [1, "2", null, true] }))
        .get("categories")
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(categories, json!(["1", "2", "", "true"]), "categories not coerced safely");
}

#[test]
fn str_array_non_array_becomes_empty() {
    assert_eq!(
        normalize(&json!({ "categories": "not-an-array" })).get("categories"),
        Some(&json!([])),
        "non-array categories accepted"
    );
    assert_eq!(
        normalize(&json!({})).get("categories"),
        Some(&json!([])),
        "missing categories accepted"
    );
}

#[test]
fn normalize_pads_series_values_to_category_length() {
    let values = normalize(&json!({ "categories": ["A", "B", "C"], "series": [{ "values": [1] }] }))
        .get("series")
        .and_then(|v| v.get(0))
        .and_then(|v| v.get("values"))
        .cloned()
        .unwrap_or(Value::Null);
    assert_eq!(values, json!([1, 0, 0]), "series not padded");
    require_text(
        &state_source(),
        "while (values.length < categories.length) values.push(0);",
        "series padding source",
    );
}

#[test]
fn normalize_supplies_placeholder_series_when_none_given() {
    let result = normalize(&json!({ "categories": ["A", "B"] }));
    let series = result.get("series").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    assert_eq!(series.len(), 1, "expected one placeholder series");
    assert_eq!(series[0].get("id"), Some(&json!("s1")), "placeholder id wrong");
    assert_eq!(series[0].get("values"), Some(&json!([0, 0])), "placeholder values wrong");
}

#[test]
fn normalize_clamps_hole_size_into_range() {
    let high = normalize(&json!({ "options": { "holeSize": 5 } }));
    assert_eq!(high["options"]["holeSize"], json!(0.85), "upper clamp failed");
    let low = normalize(&json!({ "options": { "holeSize": -1 } }));
    assert_eq!(low["options"]["holeSize"], json!(0.15), "lower clamp failed");
    let default = normalize(&json!({}));
    assert_eq!(default["options"]["holeSize"], json!(0.55), "default holeSize wrong");
}

#[test]
fn normalize_validates_type_axis_and_number_format_enums() {
    let result = normalize(&json!({
        "type": "bogus",
        "numberFormat": "bogus",
        "series": [{ "axis": "bogus" }]
    }));
    assert_eq!(result["type"], json!("column"), "invalid type not defaulted");
    assert_eq!(result["numberFormat"], json!("0"), "invalid numberFormat not defaulted");
    assert_eq!(result["series"][0]["axis"], json!("primary"), "invalid axis not defaulted");
    assert!(TYPES.contains(&"combo"), "combo type missing from enum");
}

#[test]
fn serialize_deserialize_round_trip_definition_deterministically() {
    let source = normalize(&json!({
        "id": "c1", "type": "combo", "categories": ["Q1", "Q2"],
        "series": [
            { "id": "a", "values": [1, 2], "axis": "primary" },
            { "id": "b", "values": [3, 4], "axis": "secondary" }
        ]
    }));
    let reopened = deserialize(&serialize(&source));
    assert_eq!(Some(source), reopened, "round-trip changed the definition");
}

#[test]
fn deserialize_returns_null_for_malformed_json() {
    assert_eq!(deserialize("{not json"), None, "malformed JSON did not return null");
    require_text(
        &state_source(),
        "try { return C.normalize(JSON.parse(json)); } catch (error) { return null; }",
        "deserialize safe fallback source",
    );
}

#[test]
fn self_check_verifies_combo_secondary_axis_round_trip() {
    let (pass, checks) = self_check();
    assert!(pass, "selfCheck failed: {checks:?}");
    let failed: Vec<&(String, bool)> = checks.iter().filter(|(_, ok)| !ok).collect();
    assert!(failed.is_empty(), "selfCheck reported failures: {failed:?}");
    assert!(checks.iter().any(|(name, _)| name == "axis-margin"), "secondary-axis check missing");
    require_text(
        &state_source(),
        "check(\"axis-\" + series.id, !!other && other.axis === series.axis);",
        "axis check source",
    );
}

#[test]
fn verify_round_trip_reports_per_check_detail() {
    let source = normalize(&json!({
        "categories": ["A"],
        "series": [{ "id": "s", "values": [1], "axis": "primary" }]
    }));
    let reopened = deserialize(&serialize(&source)).unwrap_or(Value::Null);
    let (pass, checks) = verify_round_trip(&source, &reopened);
    assert!(pass, "identical definitions must compare equal");
    assert!(checks.len() >= 6, "expected detailed checks, got {}", checks.len());
}

#[test]
fn list_for_slide_get_scope_charts_by_slide() {
    let mut state = fresh();
    let mut uid = 0usize;
    create_in(&mut state, &json!({ "id": "a", "slideIndex": 0, "categories": ["A"] }), &mut uid);
    create_in(&mut state, &json!({ "id": "b", "slideIndex": 1, "categories": ["B"] }), &mut uid);
    assert_eq!(list(&state).len(), 2, "expected two charts");
    let slide0 = for_slide(&state, 0);
    assert_eq!(slide0.len(), 1, "slide 0 scope wrong");
    assert_eq!(slide0[0]["id"], json!("a"), "slide 0 id wrong");
    let slide1 = for_slide(&state, 1);
    assert_eq!(slide1.len(), 1, "slide 1 scope wrong");
    assert_eq!(slide1[0]["id"], json!("b"), "slide 1 id wrong");
    assert!(get(&state, "a").is_some(), "get existing failed");
    assert!(get(&state, "missing").is_none(), "get missing should be null");
}

#[test]
fn static_str_array_declared_and_consumed_by_normalize() {
    let source = state_source();
    super::support::require_match(&source, r"function\s+strArray\s*\(", "strArray declaration missing");
    super::support::require_match(&source, r"strArray\(raw\.categories\)", "strArray not consumed by normalize");
}
