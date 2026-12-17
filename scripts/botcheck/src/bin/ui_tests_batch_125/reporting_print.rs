//! Rust port of the pagination/setup/break assertions in
//! botui/ui/suite/tests/webtest-sheet-reporting/10_reporting.js.
//! Runtime VM assertions are mirrored by a pure-Rust pagination model and
//! static source contracts against 54_reporting_print.js.

use super::reporting_model::{
    col_to_number, default_setup, normalize_setup, paper_capacity, parse_range, setup_to_json,
    ManualBreak, PageSetup, StateStore,
};
use super::support::{require_all, require_text, suite};
use serde_json::{json, Value};

const PRINT_SRC: &str = "sheet/js/modules-sheet-advanced/54_reporting_print.js";

#[derive(Clone, Debug, PartialEq)]
pub struct Break {
    pub start: i64,
    pub end: i64,
    pub manual: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub pages: i64,
    pub col_pages: i64,
    pub row_pages: i64,
    pub col_breaks: Vec<Break>,
    pub row_breaks: Vec<Break>,
    pub cols_per_page: i64,
    pub rows_per_page: i64,
    pub repeat_rows: String,
    pub reason: String,
}

fn auto_breaks(start: i64, end: i64, per_page: i64, manual: &[ManualBreak], axis: &str) -> Vec<Break> {
    let mut points = vec![start];
    let mut marks: Vec<i64> = manual
        .iter()
        .filter(|item| item.axis == axis && item.before > start && item.before <= end)
        .map(|item| item.before)
        .collect();
    marks.sort();
    for point in &marks {
        if !points.contains(point) {
            points.push(*point);
        }
    }
    points.push(end + 1);
    points.sort();
    let mut out = Vec::new();
    for index in 0..points.len().saturating_sub(1) {
        let seg_start = points[index];
        let seg_end = points[index + 1] - 1;
        if seg_end < seg_start {
            continue;
        }
        let mut cursor = seg_start;
        while cursor <= seg_end {
            out.push(Break {
                start: cursor,
                end: (cursor + per_page - 1).min(seg_end),
                manual: marks.contains(&cursor),
            });
            cursor += per_page;
        }
    }
    if out.is_empty() {
        out.push(Break { start, end, manual: false });
    }
    out
}

pub fn paginate(area: Option<&str>, setup: &PageSetup) -> Plan {
    let parsed = match parse_range(area) {
        Some(found) => found,
        None => {
            return Plan {
                pages: 0,
                col_pages: 0,
                row_pages: 0,
                col_breaks: Vec::new(),
                row_breaks: Vec::new(),
                cols_per_page: 0,
                rows_per_page: 0,
                repeat_rows: setup.repeat_rows.clone(),
                reason: "no-area".to_string(),
            };
        }
    };
    let (base_cols, base_rows) = paper_capacity(&setup.paper);
    let landscape = setup.orientation == "landscape";
    let mut cols = if landscape {
        (base_cols as f64 * 1.5).round() as i64
    } else {
        base_cols
    };
    let mut rows = if landscape {
        (base_rows as f64 * 0.7).round() as i64
    } else {
        base_rows
    };
    cols = (cols - ((setup.margins.left + setup.margins.right) * 2.0).ceil() as i64).max(2);
    rows = (rows - ((setup.margins.top + setup.margins.bottom) * 2.0).ceil() as i64).max(5);
    let factor = if setup.scale_mode == "percent" {
        setup.percent / 100.0
    } else {
        1.0
    };
    if setup.scale_mode == "fit" && setup.fit_to_width > 0.0 {
        cols = cols.max((parsed.cols as f64 / setup.fit_to_width).ceil() as i64);
    } else {
        cols = (cols as f64 * factor).round().max(2.0) as i64;
    }
    if setup.scale_mode == "fit" && setup.fit_to_height > 0.0 {
        rows = rows.max((parsed.rows as f64 / setup.fit_to_height).ceil() as i64);
    } else {
        rows = (rows as f64 * factor).round().max(5.0) as i64;
    }
    let col_breaks = auto_breaks(parsed.start_col, parsed.end_col, cols, &setup.manual_breaks, "col");
    let row_breaks = auto_breaks(parsed.start_row, parsed.end_row, rows, &setup.manual_breaks, "row");
    Plan {
        pages: (col_breaks.len() * row_breaks.len()) as i64,
        col_pages: col_breaks.len() as i64,
        row_pages: row_breaks.len() as i64,
        col_breaks,
        row_breaks,
        cols_per_page: cols,
        rows_per_page: rows,
        repeat_rows: setup.repeat_rows.clone(),
        reason: "ok".to_string(),
    }
}

pub fn state_setup(store: &StateStore) -> PageSetup {
    let state = store.state();
    normalize_setup(state.get("pageSetup"))
}

pub fn state_breaks(store: &StateStore) -> Vec<ManualBreak> {
    state_setup(store).manual_breaks
}

pub fn update_setup(store: &mut StateStore, patch: &Value) -> PageSetup {
    let current = state_setup(store);
    let mut merged = setup_to_json(&current);
    if let (Some(target), Some(source)) = (merged.as_object_mut(), patch.as_object()) {
        for (key, value) in source {
            target.insert(key.clone(), value.clone());
        }
    }
    let next = normalize_setup(Some(&merged));
    let encoded = setup_to_json(&next);
    store.mutate(move |state| {
        if let Some(object) = state.as_object_mut() {
            object.insert("pageSetup".to_string(), encoded);
        }
    });
    state_setup(store)
}

pub fn add_break(store: &mut StateStore, axis: &str, before: &str) -> bool {
    let value = if axis == "col" {
        let upper = before.to_uppercase();
        col_to_number(Some(upper.as_str()))
    } else {
        match before.parse::<f64>() {
            Ok(parsed) if parsed.is_finite() && parsed.fract() == 0.0 => parsed as i64 - 1,
            _ => -1,
        }
    };
    if value < 0 {
        return false;
    }
    let mut breaks = state_breaks(store);
    let exists = breaks.iter().any(|item| item.axis == axis && item.before == value);
    if !exists {
        breaks.push(ManualBreak { axis: axis.to_string(), before: value });
    }
    breaks.sort_by(|a, b| a.axis.cmp(&b.axis).then(a.before.cmp(&b.before)));
    let items: Vec<Value> = breaks
        .iter()
        .map(|item| json!({ "axis": item.axis, "before": item.before }))
        .collect();
    store.mutate(move |state| {
        if let Some(setup) = state.get_mut("pageSetup").and_then(|v| v.as_object_mut()) {
            setup.insert("manualBreaks".to_string(), Value::Array(items));
        }
    });
    true
}

pub fn clear_breaks(store: &mut StateStore) {
    store.mutate(|state| {
        if let Some(setup) = state.get_mut("pageSetup").and_then(|v| v.as_object_mut()) {
            setup.insert("manualBreaks".to_string(), json!([]));
        }
    });
}

#[test]
fn reporting_paginate_no_area_is_deterministic() {
    let plan = paginate(Some("nope"), &default_setup());
    assert_eq!(plan.pages, 0);
    assert_eq!(plan.reason, "no-area");
    assert!(plan.col_breaks.is_empty());
    assert!(plan.row_breaks.is_empty());
    assert_eq!(plan.col_pages, 0);
    assert_eq!(plan.row_pages, 0);
    let print = suite(PRINT_SRC);
    require_all(
        &print,
        &[
            "function paginate(area, setup) {",
            "var s = C.normalizeSetup(setup);",
            "var parsed = C.parseRange(area && area.range ? area.range : area);",
            "if (!parsed) {",
            "return { pages: 0, colPages: 0, rowPages: 0, colBreaks: [], rowBreaks: [],",
            "colsPerPage: 0, rowsPerPage: 0, repeatRows: s.repeatRows, reason: \"no-area\" };",
        ],
        "paginate no-area contract",
    );
}

#[test]
fn reporting_paginate_portrait_landscape_paper_and_percent() {
    let portrait = paginate(Some("A1:H60"), &default_setup());
    assert_eq!(portrait.reason, "ok");
    assert_eq!(portrait.cols_per_page, 8);
    assert_eq!(portrait.rows_per_page, 43);
    assert_eq!(portrait.col_pages, 1);
    assert_eq!(portrait.row_pages, 2);
    assert_eq!(portrait.pages, 2);
    assert_eq!(portrait.col_breaks, vec![Break { start: 0, end: 7, manual: false }]);
    assert_eq!(
        portrait.row_breaks,
        vec![
            Break { start: 0, end: 42, manual: false },
            Break { start: 43, end: 59, manual: false },
        ]
    );

    let mut landscape = default_setup();
    landscape.orientation = "landscape".to_string();
    let plan = paginate(Some("A1:H60"), &landscape);
    assert_eq!(plan.cols_per_page, 10);
    assert_eq!(plan.rows_per_page, 29);
    assert_eq!(plan.col_pages, 1);
    assert_eq!(plan.row_pages, 3);
    assert_eq!(plan.pages, 3);

    let mut a3 = default_setup();
    a3.paper = "A3".to_string();
    let plan = paginate(Some("A1:Z100"), &a3);
    assert_eq!(plan.cols_per_page, 26);
    assert_eq!(plan.rows_per_page, 58);
    assert_eq!(plan.col_pages, 1);
    assert_eq!(plan.row_pages, 2);
    assert_eq!(plan.pages, 2);

    let mut percent = default_setup();
    percent.scale_mode = "percent".to_string();
    percent.percent = 50.0;
    let plan = paginate(Some("A1:H60"), &percent);
    assert_eq!(plan.cols_per_page, 3);
    assert_eq!(plan.rows_per_page, 22);
    assert_eq!(plan.col_pages, 3);
    assert_eq!(plan.row_pages, 3);
    assert_eq!(plan.pages, 9);

    let print = suite(PRINT_SRC);
    require_all(
        &print,
        &[
            "var cols = landscape ? Math.round(base.cols * 1.5) : base.cols;",
            "var rows = landscape ? Math.round(base.rows * 0.7) : base.rows;",
            "var factor = s.scaleMode === \"percent\" ? s.percent / 100 : 1;",
            "if (s.scaleMode === \"fit\" && s.fitToWidth > 0) cols = Math.max(cols, Math.ceil(parsed.cols / s.fitToWidth));",
            "if (s.scaleMode === \"fit\" && s.fitToHeight > 0) rows = Math.max(rows, Math.ceil(parsed.rows / s.fitToHeight));",
        ],
        "paginate sizing contract",
    );
}

#[test]
fn reporting_manual_breaks_split_sort_dedupe_and_reverse() {
    let mut store = StateStore::new("sheet-A");
    assert!(add_break(&mut store, "col", "D"), "column break D accepted");
    let plan = paginate(Some("A1:H60"), &state_setup(&store));
    assert_eq!(
        plan.col_breaks,
        vec![
            Break { start: 0, end: 2, manual: false },
            Break { start: 3, end: 7, manual: true },
        ]
    );
    assert_eq!(plan.col_pages, 2);
    assert_eq!(plan.pages, 4);

    let mut rows = StateStore::new("sheet-A");
    assert!(add_break(&mut rows, "row", "30"));
    assert!(add_break(&mut rows, "row", "10"));
    assert!(add_break(&mut rows, "row", "10"));
    assert_eq!(
        state_breaks(&rows),
        vec![
            ManualBreak { axis: "row".to_string(), before: 9 },
            ManualBreak { axis: "row".to_string(), before: 29 },
        ]
    );
    let plan = paginate(Some("A1:H60"), &state_setup(&rows));
    assert_eq!(plan.row_breaks[1], Break { start: 9, end: 28, manual: true });
    assert_eq!(plan.row_breaks[2], Break { start: 29, end: 59, manual: true });
    clear_breaks(&mut rows);
    assert!(state_breaks(&rows).is_empty());
    let plan = paginate(Some("A1:H60"), &state_setup(&rows));
    assert_eq!(plan.row_pages, 2);

    let print = suite(PRINT_SRC);
    require_all(
        &print,
        &[
            "function autoBreaks(start, end, perPage, manual, axis) {",
            "pages: colBreaks.length * rowBreaks.length,",
            "function addBreak(axis, before) {",
            "var value = axis === \"col\" ? C.colToNumber(String(before || \"\").toUpperCase()) : Number(before) - 1;",
            "if (!Number.isInteger(value) || value < 0) {",
            "setup.manualBreaks.sort(function (a, b) { return a.axis.localeCompare(b.axis) || a.before - b.before; });",
        ],
        "manual break contract",
    );
}

#[test]
fn reporting_add_break_rejects_malformed_values() {
    let mut store = StateStore::new("sheet-A");
    assert!(!add_break(&mut store, "col", "4"), "numeric column letter rejected");
    assert!(!add_break(&mut store, "row", "0"), "zero row rejected");
    assert!(!add_break(&mut store, "row", "nope"), "non-numeric row rejected");
    assert!(state_breaks(&store).is_empty(), "rejected breaks leave state untouched");
}

#[test]
fn reporting_fit_to_width_and_height_cap_pages() {
    fn p(width: f64, height: f64) -> Plan {
        let mut setup = default_setup();
        setup.fit_to_width = width;
        setup.fit_to_height = height;
        paginate(Some("A1:Z200"), &setup)
    }
    assert_eq!(p(0.0, 0.0).col_pages, 5);
    assert_eq!(p(1.0, 0.0).col_pages, 1);
    assert_eq!(p(2.0, 0.0).cols_per_page, 13);
    assert_eq!(p(2.0, 0.0).col_pages, 2);
    assert_eq!(p(0.0, 2.0).row_pages, 2);
    assert_eq!(p(2.0, 2.0).pages, 4);
}

#[test]
fn reporting_update_setup_persists_normalized_patches() {
    let mut store = StateStore::new("sheet-A");
    let patch = json!({ "orientation": "landscape", "paper": "A3", "percent": 900 });
    let setup = update_setup(&mut store, &patch);
    assert_eq!(setup.orientation, "landscape");
    assert_eq!(setup.paper, "A3");
    assert_eq!(setup.percent, 400.0);
    let stored = store.state();
    assert_eq!(
        stored.get("pageSetup").and_then(|v| v.get("paper")).and_then(Value::as_str),
        Some("A3")
    );
    let print = suite(PRINT_SRC);
    require_all(
        &print,
        &[
            "function updateSetup(patch) {",
            "state.pageSetup = C.normalizeSetup(Object.assign({}, state.pageSetup, patch));",
            "return C.state().pageSetup;",
        ],
        "updateSetup contract",
    );
}

#[test]
fn reporting_fixed_uid_and_clock_make_identical_state() {
    fn snapshot() -> String {
        let mut store = StateStore::new("sheet-A");
        let one = super::reporting_validate::add_area(&mut store, "<same>", "A1:B2");
        let two = super::reporting_validate::add_area(&mut store, "<other>", "C3:D4");
        assert!(one.ok && two.ok, "fixture addArea calls succeed");
        match serde_json::to_string(&store.state()) {
            Ok(text) => text,
            Err(error) => format!("serialize error: {error}"),
        }
    }
    let first = snapshot();
    let second = snapshot();
    assert_eq!(first, second);
    let print = suite(PRINT_SRC);
    require_text(&print, "function makeId(prefix) {", "makeId deterministic when clock/random fixed");
}
