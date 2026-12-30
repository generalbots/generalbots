//! Offline tests for the bounded office_shape_text CLI (#4710).

use crate::shape::{evaluate, EXIT_OK, EXIT_REFUSED, EXIT_USAGE, MAX_CLI_TEXT_BYTES, SCHEMA};
use serde_json::{json, Value};

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| value.to_string()).collect()
}

fn parse(values: &[&str]) -> (i32, Value) {
    let (code, line) = evaluate(&args(values));
    let value: Value = serde_json::from_str(&line).expect("deterministic JSON output");
    assert_eq!(value.get("schema"), Some(&json!(SCHEMA)));
    (code, value)
}

#[test]
fn shape_text_cli_outputs_deterministic_glyph_cursor_break_and_selection_json() {
    let first = evaluate(&args(&["--text", "office ab-cd", "--selection", "0:6"]));
    let second = evaluate(&args(&["--text", "office ab-cd", "--selection", "0:6"]));
    assert_eq!(first, second);
    let (code, value) = parse(&["--text", "office ab-cd", "--selection", "0:6"]);
    assert_eq!(code, EXIT_OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["metrics_version"], json!("gb-pinned-metrics-1"));
    assert_eq!(value["direction"], json!("ltr"));
    assert_eq!(value["script"], json!("latin"));
    assert_eq!(value["font_family"], json!("Helvetica"));
    assert_eq!(value["font_size_css_px"], json!(12.0));
    assert!(value["glyph_count"].as_u64().unwrap_or(0) > 0);
    assert_eq!(
        value["glyphs"].as_array().map(Vec::len),
        value["glyph_count"].as_u64().map(|count| count as usize)
    );
    assert_eq!(
        value["cursor_stops"].as_array().map(Vec::len),
        value["cluster_count"].as_u64().map(|count| count as usize + 1)
    );
    assert!(value["break_opportunities"]
        .as_array()
        .map(|breaks| breaks.iter().any(|offset| offset == &json!(7)))
        .unwrap_or(false));
    assert_eq!(value["selection"]["start_byte"], json!(0));
    assert_eq!(value["selection"]["end_byte"], json!(6));
    assert_eq!(value["warnings"], json!([]));
}

#[test]
fn shape_text_cli_reports_font_script_and_unknown_glyph_warnings() {
    let (code, value) = parse(&[
        "--text-hex",
        "d985d8b1d8add8a8d8a7",
        "--font",
        "Missing Font",
        "--bold",
    ]);
    assert_eq!(code, EXIT_OK);
    assert_eq!(value["direction"], json!("rtl"));
    assert_eq!(value["script"], json!("arabic"));
    assert_eq!(value["font_family"], json!("Helvetica"));
    let warnings = value["warnings"].as_array().cloned().unwrap_or_default();
    assert!(warnings.iter().any(|warning| warning["code"] == json!("missing-font")
        && warning["requested"] == json!("Missing Font")));
    assert!(warnings
        .iter()
        .any(|warning| warning["code"] == json!("unsupported-shaping")
            && warning["script"] == json!("arabic")));
    let (unknown_code, unknown) = parse(&["--text", "\u{E000}", "--italic"]);
    assert_eq!(unknown_code, EXIT_OK);
    assert!(unknown["warnings"]
        .as_array()
        .map(|items| items.iter().any(|warning| warning["code"] == json!("unknown-glyph")))
        .unwrap_or(false));
}

#[test]
fn shape_text_cli_refuses_invalid_arguments_and_shaping_requests() {
    assert_eq!(parse(&[]).0, EXIT_USAGE);
    assert_eq!(parse(&["--text", "a", "--text-hex", "61"]).0, EXIT_USAGE);
    assert_eq!(parse(&["--text-hex", "zz"]).1["error"], json!("malformed-hex"));
    assert_eq!(parse(&["--text-hex", "ff"]).1["error"], json!("invalid-utf8"));
    assert_eq!(parse(&["--text", "a", "--bogus"]).0, EXIT_USAGE);
    assert_eq!(parse(&["--text", "a", "--selection", "0"]).0, EXIT_USAGE);
    let (size_code, size) = parse(&["--text", "a", "--size", "0"]);
    assert_eq!((size_code, size["error"].clone()), (EXIT_REFUSED, json!("invalid-size")));
    let (range_code, range) = parse(&["--text", "e\u{0301}", "--selection", "0:1"]);
    assert_eq!((range_code, range["error"].clone()), (EXIT_REFUSED, json!("invalid-selection")));
    let huge = "a".repeat(MAX_CLI_TEXT_BYTES + 1);
    let (large_code, large) = parse(&["--text", huge.as_str()]);
    assert_eq!((large_code, large["error"].clone()), (EXIT_REFUSED, json!("too-large")));
    let (help_code, help) = parse(&["--help"]);
    assert_eq!(help_code, EXIT_OK);
    assert!(help["usage"].as_str().unwrap_or("").contains("office_shape_text"));
}
