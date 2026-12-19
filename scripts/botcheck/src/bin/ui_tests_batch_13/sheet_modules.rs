use std::collections::HashMap;

use regex::Regex;
use serde_json::{json, Value};

use super::read_repo;

include!("sheet_modules_types.rs");
include!("sheet_modules_state.rs");

#[test]
fn sheet_modules_exports_expected_globals() -> Result<(), String> {
    let base = "botui/ui/suite/sheet/js/modules-sheet-advanced/";
    let files = [
        "00_registry.js", "01_core_a.js", "01_core_b.js", "02_conditional.js",
        "03_charts.js", "04_undo.js", "05_clipboard.js", "07_conditional_render.js",
        "10_i18n.js", "14_widths_a.js", "14_widths_b.js", "15_freeze.js",
        "17_filter.js", "18_charts.js", "19_notes.js", "20_select.js",
    ];
    for file in files {
        assert!(!read_repo(&format!("{base}{file}"))?.is_empty());
    }
    let core = read_repo(&format!("{base}01_core_a.js"))?;
    assert!(core.contains("function colName(idx)"));
    let clipboard = read_repo(&format!("{base}05_clipboard.js"))?;
    assert!(clipboard.contains("window.SheetClipboard = {"));
    assert!(clipboard.contains("previewFill: previewFill"));
    assert!(clipboard.contains("describeFillPreview: describeFillPreview"));
    let i18n = read_repo(&format!("{base}10_i18n.js"))?;
    assert!(i18n.contains("window.SheetI18n = {"));
    let notes = read_repo(&format!("{base}19_notes.js"))?;
    assert!(notes.contains("window.SheetNotes = {"));
    assert!(notes.contains("addNote: addNote"));
    assert!(notes.contains("clearNote: clearNote"));
    let charts = read_repo(&format!("{base}18_charts.js"))?;
    assert!(charts.contains("window.SheetChartsRender = {"));
    assert!(charts.contains("renderAll: renderAll"));
    let widths = read_repo(&format!("{base}14_widths_b.js"))?;
    assert!(widths.contains("resizeColumn: function"));
    assert!(widths.contains("resizeRow: function"));
    assert!(widths.contains("window.SheetCore.computeVisibleColRange = computeVisibleColRange"));
    Ok(())
}

#[test]
fn sheet_modules_fill_series_preserves_presentation_and_previews() -> Result<(), String> {
    assert_eq!(col_name(0), "A");
    assert_eq!(col_name(25), "Z");
    assert_eq!(col_name(26), "AA");

    let mut g: Cells = HashMap::new();
    g.insert("0,0".into(), Cell::val("1"));
    g.insert("0,1".into(), Cell::val("2"));
    g.insert("1,0".into(), Cell::val("2"));
    g.insert(
        "2,0".into(),
        Cell {
            value: Some(String::new()),
            style: Some(json!({"font_weight": "bold"})),
            format: Some("0.00".into()),
            note: Some("keep".into()),
            ..Cell::default()
        },
    );
    let plan = apply_fill(&mut g, Selection { start_row: 0, start_col: 0, end_row: 1, end_col: 0 }, 4, 0)
        .ok_or("fill produced no plan")?;
    let a3 = g.get("2,0").ok_or("A3 missing")?;
    let a4 = g.get("3,0").ok_or("A4 missing")?;
    let a5 = g.get("4,0").ok_or("A5 missing")?;
    assert_eq!(a3.value.as_deref(), Some("3"));
    assert_eq!(a4.value.as_deref(), Some("4"));
    assert_eq!(a5.value.as_deref(), Some("5"));
    assert_eq!(a3.style, Some(json!({"font_weight": "bold"})));
    assert_eq!(a3.format.as_deref(), Some("0.00"));
    assert_eq!(a3.note.as_deref(), Some("keep"));
    let sample_values: Vec<String> = plan.sample.iter().map(|(_, v)| v.clone()).collect();
    assert_eq!(sample_values, vec!["3".to_string(), "4".to_string(), "5".to_string()]);
    assert!(describe_fill_preview(&plan).contains("3, 4, 5"));
    Ok(())
}

#[test]
fn sheet_modules_clipboard_validation_widths_freeze_filters() -> Result<(), String> {
    let mut g: Cells = HashMap::new();
    g.insert("0,0".into(), Cell::val("a"));
    g.insert("0,1".into(), Cell::val("b"));
    g.insert("1,0".into(), Cell::val("c"));
    g.insert("1,1".into(), Cell::val("d"));
    let tsv = build_clipboard_tsv(&g, Selection { start_row: 0, start_col: 0, end_row: 1, end_col: 1 });
    assert_eq!(tsv, "a\tb\nc\td");

    assert!(validate_cell("12.5", &json!({"validation_type":"number","allowed_values":null})));
    assert!(!validate_cell("abc", &json!({"validation_type":"number","allowed_values":null})));
    assert!(validate_cell("Red", &json!({"validation_type":"list","allowed_values":["Red","Green"]})));
    assert!(!validate_cell("Blue", &json!({"validation_type":"list","allowed_values":["Red","Green"]})));
    assert!(!validate_cell("1.5", &json!({"validation_type":"integer","allowed_values":null})));

    let sheet = json!({"worksheets":[{"column_widths":{"0":120,"1":80},"row_heights":{"0":30},"validations":{}}]});
    let mut widths = Widths::default();
    widths.apply(&sheet);
    assert_eq!(widths.col_width(0), 845);
    assert_eq!(widths.col_width(1), 565);
    assert_eq!(widths.col_width(2), 96);
    assert_eq!(widths.row_height(0), 40);
    assert_eq!(widths.row_height(1), 24);
    assert_eq!(widths.col_x(2), 48 + 845 + 565);
    assert_eq!(round_js(((845.0 - 5.0) / 7.0) * 100.0) / 100.0, 120.0);
    assert_eq!(round_js((40.0 / (96.0 / 72.0)) * 100.0) / 100.0, 30.0);

    let freeze_sheet = json!({"worksheets":[{"frozen_rows":1,"frozen_cols":0,"validations":{}}]});
    assert_eq!(frozen_for_sheet(&freeze_sheet), (1, 0));
    assert_eq!(i18n_t("missing.key.xyz", None), "missing.key.xyz");

    assert!(matches_filter("", None));
    assert!(matches_filter("Red", Some(&json!({"values":["Red","Green"]}))));
    assert!(!matches_filter("Blue", Some(&json!({"values":["Red","Green"]}))));
    assert!(matches_filter("5", Some(&json!({"condition":">3"}))));
    assert!(!matches_filter("2", Some(&json!({"condition":">3"}))));
    assert!(matches_filter("10", Some(&json!({"condition":">=5","value2":"20"}))));
    assert!(matches_filter("Shipping", Some(&json!({"condition":"contains:Ship"}))));
    assert!(!matches_filter("Billing", Some(&json!({"condition":"contains:Ship"}))));
    assert!(!matches_filter("1.5", Some(&json!({"condition":">=5"}))));
    assert!(matches_filter("7", Some(&json!({"value1":"5","value2":"10"}))));
    assert!(!matches_filter("12", Some(&json!({"value1":"5","value2":"10"}))));
    assert!(matches_filter("banana", Some(&json!({"condition":"=banana"}))));
    assert!(!matches_filter("apple", Some(&json!({"condition":"=banana"}))));
    Ok(())
}

#[test]
fn sheet_modules_formula_fill_paste_i18n_undo_select_and_ranges() -> Result<(), String> {
    let mut g: Cells = HashMap::new();
    g.insert("0,0".into(), Cell::val("10"));
    g.insert("0,1".into(), Cell::val("5"));
    g.insert("0,0".into(), Cell::formula("=A2+B2"));
    g.insert("1,0".into(), Cell::val("1"));
    g.insert("1,1".into(), Cell::val("2"));
    let sel = Selection { start_row: 0, start_col: 0, end_row: 0, end_col: 0 };
    apply_fill(&mut g, sel, 0, 1).ok_or("right fill missing")?;
    assert_eq!(g.get("0,1").and_then(|c| c.formula.as_deref()), Some("=B2+C2"));

    g.insert("0,0".into(), Cell::formula("=$A$2+B2"));
    apply_fill(&mut g, sel, 2, 0).ok_or("down fill missing")?;
    assert_eq!(g.get("1,0").and_then(|c| c.formula.as_deref()), Some("=$A$2+B3"));
    assert_eq!(g.get("2,0").and_then(|c| c.formula.as_deref()), Some("=$A$2+B4"));

    let mut paste: Cells = HashMap::new();
    let lines = ["p\tq", "r\ts"];
    for (i, line) in lines.iter().enumerate() {
        for (j, val) in line.split('\t').enumerate() {
            let r = i as i32;
            let c = j as i32;
            write_cell(&mut paste, r, c, val, val.starts_with('='));
        }
    }
    assert_eq!(paste.get("0,0").and_then(|c| c.value.as_deref()), Some("p"));
    assert_eq!(paste.get("0,1").and_then(|c| c.value.as_deref()), Some("q"));
    assert_eq!(paste.get("1,0").and_then(|c| c.value.as_deref()), Some("r"));
    assert_eq!(paste.get("1,1").and_then(|c| c.value.as_deref()), Some("s"));

    let mut undo: Cells = HashMap::new();
    undo.insert("0,0".into(), Cell::val("old"));
    let mut stack = UndoStack::default();
    let keys = vec!["0,0".to_string()];
    stack.before_bulk(&keys, &undo);
    undo.insert("0,0".into(), Cell::val("new"));
    stack.record_bulk(&undo);
    assert!(!stack.undo.is_empty());
    stack.undo(&mut undo);
    assert_eq!(undo.get("0,0").and_then(|c| c.value.as_deref()), Some("old"));
    assert!(!stack.redo.is_empty());
    stack.redo(&mut undo);
    assert_eq!(undo.get("0,0").and_then(|c| c.value.as_deref()), Some("new"));

    let captured = select_column_range(100, 3);
    assert_eq!((captured.1, captured.3, captured.0, captured.2), (3, 3, 0, 99));
    let captured = select_row_range(26, 5);
    assert_eq!((captured.0, captured.2, captured.1, captured.3), (5, 5, 0, 25));

    let mut ranges: Vec<(i32, i32, i32, i32)> = Vec::new();
    macro_rules! add_range {
        ($r1:expr, $c1:expr, $r2:expr, $c2:expr) => {{
            let (r1, c1, r2, c2) = ($r1, $c1, $r2, $c2);
            let norm = (r1.min(r2), c1.min(c2), r1.max(r2), c1.max(c2));
            if let Some(pos) = ranges.iter().position(|r| *r == norm) {
                ranges.remove(pos);
            } else {
                ranges.push(norm);
            }
        }};
    }
    add_range!(1, 1, 3, 3);
    add_range!(5, 0, 5, 2);
    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[0].0, 1);
    assert_eq!(ranges[1].3, 2);
    add_range!(1, 1, 3, 3);
    assert_eq!(ranges.len(), 1);
    add_range!(9, 9, 10, 10);
    assert_eq!(ranges.len(), 2);
    ranges.clear();
    assert_eq!(ranges.len(), 0);

    let mut widths = Widths::default();
    widths.resize_column(2, 200.0);
    assert_eq!(widths.col_width(2), 200);
    widths.resize_row(3, 45.0);
    assert_eq!(widths.row_height(3), 45);

    let compute = |scroll_left: i32, viewport_width: i32| -> (i32, i32) {
        let col_x = |c: i32| 48 + c * 96;
        let view_right = scroll_left + viewport_width;
        let mut start = 0;
        for c in (0..16384).rev() {
            if col_x(c) < scroll_left {
                start = c;
                break;
            }
        }
        let mut end = start + 1;
        for c in start..16384 {
            if col_x(c) <= view_right {
                end = c + 1;
            } else {
                break;
            }
        }
        (start, end.min(16384))
    };
    let (start, end) = compute(0, 1000);
    assert_eq!(start, 0);
    assert!(end - start <= 14);
    let (start, end) = compute(48 + 10000 * 96, 1000);
    assert!(start > 9900);
    assert!(end > start);
    assert!(start < end && end <= 16384);
    Ok(())
}
