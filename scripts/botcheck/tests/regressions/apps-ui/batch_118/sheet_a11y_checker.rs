use super::sheet_a11y_impl::{
    collect_findings, text_at, Finding, COLOUR_KEY, HEADER_KEY, MERGED_KEY, NOALT_KEY,
};
use super::support::{require_match, require_text, suite};
use serde_json::{json, Map, Value};

const CHECKER_REL: &str = "sheet/js/modules-sheet-advanced/24_a11y_checker.js";

fn sheet(name: &str, extra: Value) -> Value {
    let mut map = Map::new();
    map.insert("name".to_string(), json!(name));
    map.insert("data".to_string(), json!({}));
    map.insert("merged_cells".to_string(), json!([]));
    map.insert("conditional_formats".to_string(), json!([]));
    map.insert("images".to_string(), json!([]));
    map.insert("drawings".to_string(), json!([]));
    if let Value::Object(extra_map) = extra {
        for (key, value) in extra_map {
            map.insert(key, value);
        }
    }
    Value::Object(map)
}

fn book(sheets: Vec<Value>, images: Option<Value>) -> Value {
    let image_list = match images {
        Some(value) => value,
        None => json!([]),
    };
    json!({ "worksheets": sheets, "images": image_list })
}

fn merge(r: i64, c: i64, r2: i64, c2: i64) -> Value {
    json!({ "start_row": r, "start_col": c, "end_row": r2, "end_col": c2 })
}

fn colour_rule(r: i64, c: i64, r2: i64, c2: i64, style: Value) -> Value {
    json!({
        "start_row": r, "start_col": c, "end_row": r2, "end_col": c2,
        "style": style
    })
}

fn of_type<'a>(findings: &'a [Finding], kind: &str) -> Vec<&'a Finding> {
    findings.iter().filter(|f| f.kind == kind).collect()
}

fn ranges_of(findings: &[&Finding]) -> Vec<String> {
    findings
        .iter()
        .map(|f| text_at(f.params.as_object().unwrap_or(&Map::new()), "range"))
        .collect()
}

#[test]
fn checker_exposes_entry_points_in_shipped_source() {
    let source = suite(CHECKER_REL);
    for name in ["collectFindings", "run", "runAndRender", "togglePanel"] {
        require_text(&source, &format!("{name}: {name}"), &format!("checker exposes {name}"));
    }
    require_text(&source, "formatFinding: format,", "checker exposes formatFinding");
    require_match(&source, r"function collectFindings\(workbook, sheetIndex\)", "collectFindings defined");
    require_text(&source, "sheet-a11y-finding-merged", "merged finding key");
    require_text(&source, "sheet-a11y-finding-color-only", "colour finding key");
    require_text(&source, "sheet-a11y-finding-no-alt", "no-alt finding key");
    require_text(&source, "sheet-a11y-finding-no-header", "no-header finding key");
    require_text(&source, "sheet-a11y-unnamed-image", "unnamed image fallback key");
}

#[test]
fn merged_ranges_are_reported_with_sheet_and_a1_addresses() {
    let results = collect_findings(
        &book(vec![sheet("Merged", json!({ "merged_cells": [merge(0, 0, 2, 3)] }))], None),
        0,
    );
    let found = of_type(&results, "merged");
    assert_eq!(found.len(), 1, "expected one merged finding");
    assert_eq!(found[0].sheet_name, "Merged");
    assert_eq!(found[0].params["range"], json!("A1:D3"));
    assert_eq!(found[0].key, MERGED_KEY);

    let single = collect_findings(
        &book(vec![sheet("Merged", json!({ "merged_cells": [merge(5, 1, 5, 1)] }))], None),
        0,
    );
    assert_eq!(ranges_of(&of_type(&single, "merged")), vec!["B6"]);

    let many = collect_findings(
        &book(
            vec![sheet(
                "Merged",
                json!({ "merged_cells": [merge(0, 0, 2, 3), merge(5, 1, 5, 1), merge(9, 2, 10, 4)] }),
            )],
            None,
        ),
        0,
    );
    let ranges = ranges_of(&of_type(&many, "merged"));
    assert_eq!(ranges.len(), 3);
    assert!(ranges.iter().any(|r| r == "A1:D3"));
    assert!(ranges.iter().any(|r| r == "B6"));
    assert!(ranges.iter().any(|r| r == "C10:E11"));

    let wide = collect_findings(
        &book(vec![sheet("Merged", json!({ "merged_cells": [merge(0, 26, 0, 27)] }))], None),
        0,
    );
    assert_eq!(ranges_of(&of_type(&wide, "merged")), vec!["AA1:AB1"]);
}

#[test]
fn colour_only_rules_are_flagged_with_alternatives_exempt() {
    let results = collect_findings(
        &book(
            vec![sheet(
                "Formats",
                json!({ "conditional_formats": [colour_rule(1, 0, 4, 0, json!({ "background": "#f00" }))] }),
            )],
            None,
        ),
        0,
    );
    let found = of_type(&results, "color-only");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].params["range"], json!("A2:A5"));
    assert_eq!(found[0].key, COLOUR_KEY);

    let icon = collect_findings(
        &book(
            vec![sheet(
                "Formats",
                json!({ "conditional_formats": [colour_rule(0, 0, 0, 0, json!({ "background": "#f00", "icon": "!" }))] }),
            )],
            None,
        ),
        0,
    );
    assert!(of_type(&icon, "color-only").is_empty(), "icon alternative ignored");

    let pattern = collect_findings(
        &book(
            vec![sheet(
                "Formats",
                json!({ "conditional_formats": [colour_rule(0, 0, 0, 0, json!({ "fill": "#00f", "pattern": "diagonal" }))] }),
            )],
            None,
        ),
        0,
    );
    assert!(of_type(&pattern, "color-only").is_empty(), "pattern alternative ignored");

    let weight = collect_findings(
        &book(
            vec![sheet(
                "Formats",
                json!({ "conditional_formats": [colour_rule(0, 0, 0, 0, json!({ "font_weight": "bold" }))] }),
            )],
            None,
        ),
        0,
    );
    assert!(of_type(&weight, "color-only").is_empty(), "non-colour style not flagged");
}

#[test]
fn missing_alt_text_is_flagged_for_images_drawings_and_workbook_images() {
    let image = collect_findings(
        &book(vec![sheet("Pictures", json!({ "images": [{ "name": "chart1", "alt": "" }] }))], None),
        0,
    );
    let found = of_type(&image, "no-alt");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].params["name"], json!("chart1"));
    assert_eq!(found[0].key, NOALT_KEY);

    let with_alt = collect_findings(
        &book(
            vec![sheet("Pictures", json!({ "images": [{ "name": "chart1", "alt": "Quarterly revenue" }] }))],
            None,
        ),
        0,
    );
    assert!(of_type(&with_alt, "no-alt").is_empty(), "alt text honoured");

    let drawing = collect_findings(
        &book(vec![sheet("Pictures", json!({ "drawings": [{ "name": "logo" }] }))], None),
        0,
    );
    assert_eq!(of_type(&drawing, "no-alt").len(), 1, "drawing scanned");

    let workbook_image = collect_findings(
        &book(vec![sheet("Pictures", json!({}))], Some(json!([{ "id": "img9" }]))),
        0,
    );
    let found = of_type(&workbook_image, "no-alt");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].params["name"], json!("img9"));

    let unnamed = collect_findings(
        &book(vec![sheet("Pictures", json!({ "images": [{}] }))], None),
        0,
    );
    let found = of_type(&unnamed, "no-alt");
    assert_eq!(found.len(), 1);
    match found[0].params["name"].as_str() {
        Some(name) => assert!(!name.is_empty(), "fallback name is non-empty"),
        None => assert!(false, "name must be a string"),
    }
}

#[test]
fn missing_header_row_detection_handles_data_headers_and_empty_sheets() {
    let no_header = collect_findings(
        &book(
            vec![sheet(
                "Data",
                json!({ "data": { "1,0": { "value": "x" }, "2,0": { "formula": "=1+1" } } }),
            )],
            None,
        ),
        0,
    );
    let found = of_type(&no_header, "no-header");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].key, HEADER_KEY);
    assert_eq!(found[0].sheet_name, "Data");

    let header = collect_findings(
        &book(
            vec![sheet("Data", json!({ "data": { "0,0": { "value": "Name" }, "1,0": { "value": "Ada" } } }))],
            None,
        ),
        0,
    );
    assert!(of_type(&header, "no-header").is_empty(), "header row honoured");

    let empty = collect_findings(&book(vec![sheet("Data", json!({}))], None), 0);
    assert!(of_type(&empty, "no-header").is_empty(), "empty data not flagged");
}

#[test]
fn clean_and_empty_workbooks_report_zero_findings() {
    let clean = collect_findings(
        &book(
            vec![sheet(
                "Clean",
                json!({
                    "data": { "0,0": { "value": "Name" }, "1,0": { "value": "Ada" } },
                    "conditional_formats": [colour_rule(1, 0, 1, 0, json!({ "background": "#0f0", "icon": "ok" }))],
                    "images": [{ "name": "logo", "alt": "Company logo" }]
                }),
            )],
            None,
        ),
        0,
    );
    assert!(clean.is_empty(), "expected zero findings");
    let empty_book = Value::Object(Map::new());
    assert!(collect_findings(&empty_book, 0).is_empty(), "empty workbook");
}

#[test]
fn findings_are_deterministic_ordered_and_well_formed() {
    let mixed = book(
        vec![sheet(
            "Mixed",
            json!({
                "merged_cells": [merge(0, 0, 0, 1)],
                "conditional_formats": [colour_rule(1, 0, 1, 0, json!({ "background": "#f00" }))],
                "images": [{ "name": "chart" }],
                "data": { "1,0": { "value": "x" } }
            }),
        )],
        None,
    );
    let first = collect_findings(&mixed, 0);
    let second = collect_findings(&mixed, 0);
    assert_eq!(first, second, "repeated calls differ");
    let types: Vec<&str> = first.iter().map(|f| f.kind.as_str()).collect();
    assert_eq!(types.join(","), "merged,color-only,no-alt,no-header");
    for item in &first {
        assert!(!item.key.is_empty(), "finding key missing");
        assert!(item.params.is_object(), "finding params missing");
        assert!(!item.severity.is_empty(), "severity missing");
    }

    let malformed = collect_findings(
        &book(
            vec![sheet(
                "Bad",
                json!({
                    "merged_cells": [null, 7],
                    "conditional_formats": [null],
                    "images": [null]
                }),
            )],
            None,
        ),
        0,
    );
    assert_eq!(malformed.len(), 1, "malformed entries skipped without throwing");

    let fallback = collect_findings(
        &book(vec![sheet("First", json!({ "merged_cells": [merge(0, 0, 0, 0)] }))], None),
        99,
    );
    assert_eq!(fallback.len(), 1);
    assert_eq!(fallback[0].sheet_name, "First");
}
