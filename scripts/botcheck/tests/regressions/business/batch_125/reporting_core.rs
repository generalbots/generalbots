//! Rust port of botui/ui/suite/tests/webtest-sheet-reporting/10_reporting.js
//! (core helper, normalization, storage and escaping assertions).

use super::reporting_model::*;
use super::support::{require_all, require_text, suite};
use serde_json::{json, Value};

#[test]
fn reporting_core_exports_and_namespaces() {
    let core = suite(CORE_SRC);
    for name in [
        "t", "sheetId", "storageKey", "defaultSetup", "normalizeSetup", "emptyState",
        "state", "save", "mutate", "element", "escapeHtml", "colToNumber",
        "numberToCol", "parseRange", "focusables", "setStatus", "makeDialog", "flash",
    ] {
        require_text(&core, &format!("    {name}: {name},"), "core helper export");
    }
    require_text(&core, "var MAX_ITEMS = 200;", "core MAX_ITEMS constant");
    require_text(&core, "MAX_ITEMS: MAX_ITEMS,", "core exports MAX_ITEMS");
    require_text(&core, "window.SheetReportingCore = {", "core namespace installed");
    for (file, binding) in [
        ("54_reporting_print.js", "window.SheetReportingPrint = {"),
        ("55_reporting_preview.js", "window.SheetReportingPreview = {"),
        ("56_reporting_dashboard.js", "window.SheetReportingDashboard = {"),
        ("57_reporting_schedule.js", "window.SheetReportingSchedule = {"),
        ("58_reporting_boot.js", "window.SheetReporting = {"),
    ] {
        let module = suite(&format!("sheet/js/modules-sheet-advanced/{file}"));
        require_text(&module, binding, "reporting namespace installed");
    }
}

#[test]
fn reporting_print_module_exports_helpers() {
    let print = suite("sheet/js/modules-sheet-advanced/54_reporting_print.js");
    for (name, sig) in [
        ("addArea", "function addArea(fields) {"),
        ("clearArea", "function clearArea(id) {"),
        ("clearAreas", "function clearAreas() {"),
        ("summary", "function summary() {"),
        ("updateSetup", "function updateSetup(patch) {"),
        ("paginate", "function paginate(area, setup) {"),
        ("addBreak", "function addBreak(axis, before) {"),
        ("clearBreaks", "function clearBreaks() {"),
        ("validateArea", "function validateArea(fields) {"),
    ] {
        require_text(&print, sig, "print helper function");
        require_text(&print, &format!("    {name}: {name},"), "print helper export");
    }
}

#[test]
fn reporting_shipped_paper_table_capacities() {
    assert_eq!(paper_capacity("A4"), (8, 45));
    assert_eq!(paper_capacity("A3"), (12, 60));
    assert_eq!(paper_capacity("Letter"), (9, 42));
    assert_eq!(paper_capacity("Legal"), (9, 52));
    let print = suite("sheet/js/modules-sheet-advanced/54_reporting_print.js");
    require_all(
        &print,
        &[
            "A4: { cols: 8, rows: 45 },",
            "A3: { cols: 12, rows: 60 },",
            "Letter: { cols: 9, rows: 42 },",
            "Legal: { cols: 9, rows: 52 },",
        ],
        "shipped paper table",
    );
}

#[test]
fn reporting_col_to_number_zero_based_case_insensitive() {
    assert_eq!(col_to_number(Some("A")), 0);
    assert_eq!(col_to_number(Some("z")), 25);
    assert_eq!(col_to_number(Some("AA")), 26);
    assert_eq!(col_to_number(Some("AB")), 27);
    assert_eq!(col_to_number(Some("ZZ")), 701);
    let core = suite(CORE_SRC);
    require_all(
        &core,
        &[
            "function colToNumber(letters) {",
            "var upper = String(letters || \"\").toUpperCase();",
            "var code = upper.charCodeAt(i) - 64;",
            "return value > 0 ? value - 1 : -1;",
        ],
        "colToNumber contract",
    );
}

#[test]
fn reporting_col_to_number_rejects_bad_input() {
    for value in ["", "A1", "4", "A B", "AA!"] {
        assert_eq!(col_to_number(Some(value)), -1, "rejected {value:?}");
    }
    assert_eq!(col_to_number(None), -1, "null rejected");
}

#[test]
fn reporting_number_to_col_is_inverse() {
    assert_eq!(number_to_col(0), "A");
    assert_eq!(number_to_col(25), "Z");
    assert_eq!(number_to_col(26), "AA");
    assert_eq!(number_to_col(-5), "A");
    for index in [0_i64, 7, 25, 26, 51, 701] {
        let letters = number_to_col(index);
        assert_eq!(col_to_number(Some(letters.as_str())), index, "round-trip {index}");
    }
    let core = suite(CORE_SRC);
    require_text(&core, "function numberToCol(index) {", "numberToCol helper");
    require_text(&core, "var value = Math.max(0, Number(index) || 0) + 1;", "negative clamps to A");
}

#[test]
fn reporting_parse_range_normalises_sorts_and_qualifies() {
    assert_eq!(
        parse_range(Some("A1:C2")),
        Some(Range {
            sheet: String::new(), start_col: 0, end_col: 2, start_row: 0, end_row: 1,
            cols: 3, rows: 2,
        })
    );
    assert_eq!(
        parse_range(Some("D10:B2")),
        Some(Range {
            sheet: String::new(), start_col: 1, end_col: 3, start_row: 1, end_row: 9,
            cols: 3, rows: 9,
        })
    );
    let qualified = match parse_range(Some("  data!b2:c3 ")) {
        Some(found) => found,
        None => {
            assert!(false, "qualified range must parse");
            return;
        }
    };
    assert_eq!(qualified.sheet, "DATA");
    assert_eq!(qualified.start_col, 1);
    assert_eq!(qualified.end_col, 2);
    assert_eq!(qualified.start_row, 1);
    assert_eq!(qualified.end_row, 2);
    let multi = match parse_range(Some("AA1:AB3")) {
        Some(found) => found,
        None => {
            assert!(false, "multi-letter range must parse");
            return;
        }
    };
    assert_eq!(multi.start_col, 26);
    assert_eq!(multi.end_col, 27);
    assert_eq!(multi.cols, 2);
    assert_eq!(multi.rows, 3);
    let core = suite(CORE_SRC);
    require_text(
        &core,
        "/^(?:([A-Z0-9_]+)!)?([A-Z]+[1-9][0-9]*):([A-Z]+[1-9][0-9]*)$/.exec(raw);",
        "parseRange regex contract",
    );
}

#[test]
fn reporting_parse_range_rejects_malformed_inputs() {
    for value in ["", "A1", "A0:B2", "1A:B2", "A1:", "AA:B2", "$A$1:$B$2", "A1:B2:C3"] {
        assert_eq!(parse_range(Some(value)), None, "rejected {value:?}");
    }
    assert_eq!(parse_range(None), None, "null rejected");
    assert_eq!(parse_range(Some("42")), None, "numeric input rejected");
}

#[test]
fn reporting_default_setup_shape_and_normalization() {
    let setup = default_setup();
    assert_eq!(setup.orientation, "portrait");
    assert_eq!(setup.paper, "A4");
    assert_eq!(setup.margins, Margins { top: 0.5, bottom: 0.5, left: 0.5, right: 0.5 });
    assert_eq!(setup.scale_mode, "fit");
    assert_eq!(setup.fit_to_width, 1.0);
    assert_eq!(setup.fit_to_height, 0.0);
    assert_eq!(setup.percent, 100.0);
    assert_eq!(setup.footer.center, "page");
    assert_eq!(setup.footer.right, "sheet");
    assert_eq!(setup.page_order, "down");
    assert!(!setup.gridlines);
    assert_eq!(normalize_setup(None), default_setup());
    assert_eq!(normalize_setup(Some(&Value::Null)), default_setup());
    assert_eq!(normalize_setup(Some(&json!("x"))), default_setup());

    let input = json!({
        "orientation": "diagonal", "paper": "A2", "scaleMode": "zoom",
        "fitToWidth": 99, "fitToHeight": -4, "percent": 900,
        "margins": { "top": -2, "left": 12 },
        "gridlines": "yes", "headings": 1, "blackWhite": 0
    });
    let setup = normalize_setup(Some(&input));
    assert_eq!(setup.orientation, "portrait");
    assert_eq!(setup.paper, "A4");
    assert_eq!(setup.scale_mode, "fit");
    assert_eq!(setup.fit_to_width, 20.0);
    assert_eq!(setup.fit_to_height, 0.0);
    assert_eq!(setup.percent, 400.0);
    assert_eq!(setup.margins.top, 0.0);
    assert_eq!(setup.margins.left, 3.0);
    assert_eq!(setup.margins.right, 0.5);
    assert!(setup.gridlines);
    assert!(setup.headings);
    assert!(!setup.black_white);
    let core = suite(CORE_SRC);
    require_text(&core, "function normalizeSetup(parsed) {", "normalizeSetup helper");
    require_text(&core, "function numberIn(value, min, max, fallback) {", "numberIn helper");
}

#[test]
fn reporting_normalize_setup_truncates_and_filters_breaks() {
    let input = json!({
        "header": { "left": "abcdef", "center": null },
        "footer": { "right": 77 },
        "repeatRows": "1:9", "repeatCols": "A:D"
    });
    let setup = normalize_setup(Some(&input));
    assert_eq!(setup.header.left, "abcdef");
    assert_eq!(setup.header.center, "");
    assert_eq!(setup.footer.right, "77");
    assert_eq!(setup.repeat_rows, "1:9");
    assert_eq!(setup.repeat_cols, "A:D");
    let long = "x".repeat(129);
    let long_input = json!({ "header": { "left": long.clone() }, "repeatRows": long.clone() });
    let long_setup = normalize_setup(Some(&long_input));
    assert_eq!(long_setup.header.left.chars().count(), 120);
    assert_eq!(long_setup.repeat_rows.chars().count(), 40);

    let breaks = json!({
        "manualBreaks": [
            { "axis": "col", "before": 3 }, { "axis": "row", "before": 0 },
            { "axis": "col", "before": 2.5 }, { "axis": "sideways", "before": 4 },
            null, { "axis": "row", "before": -1 }
        ]
    });
    let setup = normalize_setup(Some(&breaks));
    assert_eq!(
        setup.manual_breaks,
        vec![
            ManualBreak { axis: "col".to_string(), before: 3 },
            ManualBreak { axis: "row".to_string(), before: 0 },
        ]
    );
    let mut many = Vec::new();
    for index in 0..80 {
        many.push(json!({ "axis": "row", "before": index }));
    }
    let setup = normalize_setup(Some(&json!({ "manualBreaks": many })));
    assert_eq!(setup.manual_breaks.len(), 50);
}

#[test]
fn reporting_number_in_known_quirk_coerces_null_to_zero() {
    assert_eq!(normalize_setup(Some(&json!({ "fitToWidth": null }))).fit_to_width, 0.0);
    assert_eq!(normalize_setup(Some(&json!({}))).percent, 100.0);
    assert_eq!(normalize_setup(Some(&json!({ "percent": "nope" }))).percent, 100.0);
}

#[test]
fn reporting_storage_scope_empty_state_and_round_trip() {
    let mut store = StateStore::new("sheet-A");
    assert_eq!(store.storage_key(), "gb-sheet-reporting:sheet-A");
    let empty = empty_state();
    assert_eq!(empty.get("version").and_then(Value::as_i64), Some(1));
    assert_eq!(empty.get("localOnly").and_then(Value::as_bool), Some(false));
    for key in ["printAreas", "dashboards", "schedules"] {
        match empty.get(key) {
            Some(Value::Array(items)) => assert!(items.is_empty(), "{key} starts empty"),
            _ => assert!(false, "{key} must be an array"),
        }
    }
    assert_eq!(store.state(), empty, "missing storage falls back to empty state");
    store.stored = Some("{not-json".to_string());
    assert_eq!(store.state(), empty, "corrupt storage falls back to empty state");
    store.stored = None;

    let mut next = empty_state();
    if let Some(object) = next.as_object_mut() {
        object.insert(
            "printAreas".to_string(),
            json!([{ "id": "a", "name": "<n>", "range": "A1:B2" }]),
        );
    }
    if let Some(setup) = next.get_mut("pageSetup").and_then(Value::as_object_mut) {
        setup.insert("orientation".to_string(), json!("landscape"));
    }
    assert!(store.save(&next), "save returns true");
    let loaded = store.state();
    match loaded.get("printAreas").and_then(Value::as_array) {
        Some(items) => assert_eq!(items.len(), 1),
        None => assert!(false, "printAreas persisted"),
    }
    assert_eq!(
        loaded.get("pageSetup").and_then(|v| v.get("orientation")).and_then(Value::as_str),
        Some("landscape")
    );

    let result = store.mutate(|state| {
        if let Some(setup) = state.get_mut("pageSetup").and_then(Value::as_object_mut) {
            setup.insert("paper".to_string(), json!("A3"));
        }
        "done"
    });
    assert_eq!(result, "done");
    assert_eq!(
        store.state().get("pageSetup").and_then(|v| v.get("paper")).and_then(Value::as_str),
        Some("A3")
    );
    let core = suite(CORE_SRC);
    require_all(
        &core,
        &[
            "function sheetId() {",
            "function storageKey() {",
            "return \"gb-sheet-reporting:\" + sheetId();",
            "function emptyState() {",
            "version: 1,",
            "localOnly: false,",
            "function state() {",
            "if (!raw) return emptyState();",
            "return normalize(JSON.parse(raw));",
            "} catch (error) {",
            "function save(next) {",
            "localStorage.setItem(storageKey(), JSON.stringify(next));",
            "function mutate(fn) {",
            "var result = fn(current);",
            "save(current);",
            "return result;",
        ],
        "storage/state contract",
    );
}

#[test]
fn reporting_escape_html_covers_five_characters() {
    assert_eq!(
        escape_html(Some("<a href=\"x\">&'</a>")),
        "&lt;a href=&quot;x&quot;&gt;&amp;&#39;&lt;/a&gt;"
    );
    assert_eq!(escape_html(None), "");
    let core = suite(CORE_SRC);
    require_all(
        &core,
        &[
            "function escapeHtml(value) {",
            "return String(value == null ? \"\" : value)",
            ".replace(/&/g, \"&amp;\").replace(/</g, \"&lt;\").replace(/>/g, \"&gt;\")",
            ".replace(/\"/g, \"&quot;\").replace(/'/g, \"&#39;\");",
        ],
        "escapeHtml contract",
    );
}
