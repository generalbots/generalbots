use super::audit_graph_core::*;
use super::audit_graph_model::*;
use super::sheet_audit_harness::ORDER;
use super::support::{require_text, suite};
use serde_json::{json, Map, Value};

fn make_book() -> Value {
    json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [
            { "name": "Sheet1", "data": {} },
            { "name": "Sheet2", "data": {} }
        ]
    })
}

fn set_cell(book: &mut Value, sheet: usize, row: i64, col: i64, data: Value) {
    let mut cell = Map::new();
    cell.insert("value".to_string(), json!(""));
    cell.insert("formula".to_string(), json!(""));
    cell.insert("comment".to_string(), json!(""));
    if let Value::Object(extra) = data {
        for (key, value) in extra {
            cell.insert(key, value);
        }
    }
    if let Some(Value::Array(sheets)) = book.get_mut("worksheets") {
        if let Some(Value::Object(ws)) = sheets.get_mut(sheet) {
            if let Some(Value::Object(map)) = ws.get_mut("data") {
                map.insert(format!("{row},{col}"), Value::Object(cell));
            }
        }
    }
}

fn ref_after_bang(node: &TraceNode) -> String {
    node.ref_str
        .split('!')
        .last()
        .unwrap_or(node.ref_str.as_str())
        .to_string()
}

#[test]
fn nine_shipped_modules_export_graph_eval_ui_and_boot_contracts() {
    assert_eq!(ORDER.len(), 9, "expected nine shipped modules");
    let graph_src = suite("sheet/js/modules-sheet-advanced/25_audit_graph.js");
    let reports_src = suite("sheet/js/modules-sheet-advanced/25a_audit_reports.js");
    let eval_src = suite("sheet/js/modules-sheet-advanced/26_audit_eval.js");
    let engine_src = suite("sheet/js/modules-sheet-advanced/26a_audit_engine.js");
    let panel_src = suite("sheet/js/modules-sheet-advanced/27_audit_panel.js");
    let sections_src = suite("sheet/js/modules-sheet-advanced/28_audit_sections.js");
    let sections2_src = suite("sheet/js/modules-sheet-advanced/28a_audit_sections2.js");
    let overlay_src = suite("sheet/js/modules-sheet-advanced/29_audit_overlay.js");
    let boot_src = suite("sheet/js/modules-sheet-advanced/30_audit_boot.js");
    for (name, source) in [
        ("SheetAuditGraph", &graph_src),
        ("__SheetAuditGraphInternals", &graph_src),
        ("SheetAuditEval", &eval_src),
        ("__SheetAuditEvalInternals", &eval_src),
        ("SheetAuditUI", &panel_src),
        ("SheetAuditT", &panel_src),
        ("SheetAuditSections", &sections_src),
        ("MAX_EVAL_CELLS", &sections2_src),
        ("SheetAuditOverlay", &overlay_src),
        ("SheetAdvancedAudit", &boot_src),
    ] {
        require_text(source, name, &format!("{name} exported or declared"));
    }
    require_text(&reports_src, "trace: trace", "25a extends SheetAuditGraph with trace");
    require_text(&reports_src, "findCycles: findCycles", "25a adds findCycles");
    require_text(&engine_src, "window.SheetAuditEval.evaluate = evaluate;", "26a adds evaluate");
    require_text(
        &boot_src,
        "button.dataset.auditWired = \"true\";",
        "30_audit_boot wires toolbar button",
    );
}

#[test]
fn column_helpers_round_trip_across_boundaries() {
    for (idx, name) in [
        (0, "A"),
        (25, "Z"),
        (26, "AA"),
        (51, "AZ"),
        (52, "BA"),
        (701, "ZZ"),
        (702, "AAA"),
    ] {
        assert_eq!(col_name(idx), name, "colName({idx})");
        assert_eq!(col_idx(name), idx, "colIdx({name})");
    }
    assert_eq!(col_idx("$C$4"), 2, "absolute markers ignored");
    assert_eq!(col_idx("a"), 0, "lowercase column accepted");
}

#[test]
fn cell_id_and_parse_id_round_trip() {
    let id = cell_id(2, 4, 7);
    assert_eq!(id, "2:4,7");
    assert_eq!(
        parse_id(&id),
        ParsedId {
            sheet_idx: 2,
            row: 4,
            col: 7
        }
    );
}

#[test]
fn parse_ref_resolves_local_absolute_quoted_and_cross_sheet_refs() {
    let book = make_book();
    let sheets: Vec<Value> = book["worksheets"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(
        parse_ref("A1", &sheets),
        Some(ParsedRef {
            sheet_name: String::new(),
            sheet_idx: 0,
            row: 0,
            col: 0,
            ref_str: "A1".to_string()
        })
    );
    assert_eq!(
        parse_ref("$B$3", &sheets),
        Some(ParsedRef {
            sheet_name: String::new(),
            sheet_idx: 0,
            row: 2,
            col: 1,
            ref_str: "B3".to_string()
        })
    );
    assert_eq!(parse_ref("Sheet2!C4", &sheets).map(|r| r.sheet_idx), Some(1));
    assert_eq!(parse_ref("'Sheet2'!D5", &sheets).map(|r| r.sheet_idx), Some(1));
    assert_eq!(parse_ref("Nope!A1", &sheets).map(|r| r.sheet_idx), Some(-1));
    assert_eq!(parse_ref("not-a-ref", &sheets), None);
}

#[test]
fn extract_refs_masks_strings_functions_and_duplicates() {
    let texts = |formula: &str| -> Vec<String> {
        extract_refs(formula).into_iter().map(|r| r.text).collect()
    };
    assert_eq!(texts("=A1+B2"), vec!["A1", "B2"]);
    let ranges = extract_refs("=SUM(A1:A3)");
    let range = match ranges.first() {
        Some(range) => range,
        None => {
            assert!(false, "missing range reference");
            return;
        }
    };
    assert_eq!(range.text, "A1:A3");
    assert_eq!(range.end_row, 2);
    assert_eq!(range.end_col, 0);
    assert_eq!(texts("=\"A1\"+B2"), vec!["B2"]);
    assert_eq!(texts("=LOG10(2)+A1"), vec!["A1"]);
    assert_eq!(extract_refs("=A1+A1").len(), 1);
    let cross = extract_refs("=Sheet2!A1");
    assert_eq!(
        cross.first().map(|item| item.sheet_name.as_str()),
        Some("Sheet2")
    );
}

#[test]
fn iterative_flag_recognises_documented_calculation_keys() {
    assert!(!iterative_flag(&json!({ "calculation": {} })));
    for key in [
        "iterate",
        "iterative",
        "iterativeCalculation",
        "iterative_calculation",
        "enableIterative",
    ] {
        let mut calculation = Map::new();
        calculation.insert(key.to_string(), json!(true));
        assert!(
            iterative_flag(&json!({ "calculation": Value::Object(calculation) })),
            "flag key {key}"
        );
    }
    assert!(iterative_flag(&json!({ "iterative": true })));
}

#[test]
fn normalize_snapshot_copies_data_and_folds_grid_cells() {
    let mut book = make_book();
    set_cell(&mut book, 0, 0, 0, json!({ "value": 1, "formula": "" }));
    let mut snapshot = normalize_snapshot(&book, 0, None);
    snapshot["worksheets"][0]["data"]["0,0"] = json!({ "value": "mutated" });
    assert!(book["worksheets"][0]["data"].get("0,0").is_some());
    assert_eq!(snapshot["sheetIndex"], json!(0));
    assert_eq!(snapshot["iterative"], json!(false));

    let book2 = make_book();
    let mut book2 = book2;
    set_cell(&mut book2, 0, 0, 0, json!({ "value": 1, "formula": "" }));
    let grid = json!({ "0,0": { "value": 9, "formula": "=9", "comment": "live" } });
    let folded = normalize_snapshot(&book2, 0, Some(&grid));
    assert_eq!(folded["worksheets"][0]["data"]["0,0"]["value"], json!(9));
    assert_eq!(book2["worksheets"][0]["data"]["0,0"]["value"], json!(1));
}

#[test]
fn build_graph_links_chain_and_trace_respects_direction_and_depth() {
    let mut book = make_book();
    set_cell(&mut book, 0, 0, 0, json!({ "value": 1 }));
    for col in 1..=5 {
        let formula = format!("{}1+1", col_name(col - 1));
        set_cell(&mut book, 0, 0, col, json!({ "formula": formula, "value": col + 1 }));
    }
    let snapshot = normalize_snapshot(&book, 0, None);
    let graph = build_graph(&snapshot);
    assert_eq!(graph.cells.len(), 6, "six cells in the chain");
    assert_eq!(graph.links, 5, "five edges");
    assert_eq!(graph.formula_count, 5, "five formulas");
    let pre = trace(&graph, &cell_id(0, 0, 5), "precedents", 5);
    assert_eq!(pre.nodes.len(), 6);
    assert_eq!(pre.levels, 5);
    assert_eq!(
        pre.nodes.iter().map(ref_after_bang).collect::<Vec<_>>(),
        vec!["F1", "E1", "D1", "C1", "B1", "A1"]
    );
    let dep = trace(&graph, &cell_id(0, 0, 0), "dependents", 5);
    assert_eq!(
        dep.nodes.iter().map(ref_after_bang).collect::<Vec<_>>(),
        vec!["A1", "B1", "C1", "D1", "E1", "F1"]
    );
    assert_eq!(dep.levels, 5);
}

#[test]
fn trace_depth_is_clamped_to_one_through_twelve() {
    let mut book = json!({
        "name": "audit-book",
        "calculation": {},
        "worksheets": [{ "name": "S", "data": {} }]
    });
    for row in 0..14 {
        let value = if row == 0 {
            "1".to_string()
        } else {
            format!("A{}+1", row)
        };
        let formula = if row == 0 {
            String::new()
        } else {
            format!("={value}")
        };
        set_cell(&mut book, 0, row, 0, json!({ "value": value, "formula": formula }));
    }
    let graph = build_graph(&normalize_snapshot(&book, 0, None));
    let top = cell_id(0, 13, 0);
    assert_eq!(trace(&graph, &top, "precedents", 1).levels, 1);
    assert_eq!(trace(&graph, &top, "precedents", 99).levels, 12);
    assert_eq!(trace(&graph, &top, "precedents", 0).levels, 5);
}

#[test]
fn diamond_graph_deduplicates_shared_precedent() {
    let book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 1, "formula": "" },
            "0,1": { "value": 2, "formula": "=A1+1" },
            "0,2": { "value": 2, "formula": "=A1+1" },
            "0,3": { "value": 4, "formula": "=B1+C1" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let graph = build_graph(&normalize_snapshot(&book, 0, None));
    let preview = trace(&graph, &cell_id(0, 0, 3), "precedents", 6);
    let a1_count = preview
        .nodes
        .iter()
        .filter(|node| node.ref_str.contains("A1"))
        .count();
    assert_eq!(a1_count, 1, "A1 visited once");
    assert_eq!(preview.levels, 2);
}

#[test]
fn range_cross_sheet_and_truncation_precedents() {
    let range_book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "1,0": { "value": 6, "formula": "=SUM(A1:A3)" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let range_graph = build_graph(&normalize_snapshot(&range_book, 0, None));
    let pre = range_graph
        .precedents
        .get(&cell_id(0, 1, 0))
        .cloned()
        .unwrap_or_default();
    assert_eq!(pre.len(), 3, "A1, A2, A3");
    assert!(pre.contains(&cell_id(0, 0, 0)));
    assert!(pre.contains(&cell_id(0, 2, 0)));

    let cross_book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 7, "formula": "=Sheet2!B2*2" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let cross_graph = build_graph(&normalize_snapshot(&cross_book, 0, None));
    let pre = cross_graph
        .precedents
        .get(&cell_id(0, 0, 0))
        .cloned()
        .unwrap_or_default();
    assert_eq!(pre.len(), 1);
    assert_eq!(pre[0], cell_id(1, 1, 1));
    assert_eq!(
        cross_graph.cells.get(&pre[0]).map(|c| c.missing),
        Some(true),
        "absent target marked missing"
    );

    let wide_book = json!({
        "name": "audit-book", "calculation": {},
        "worksheets": [{ "name": "Sheet1", "data": {
            "0,0": { "value": 0, "formula": "=SUM(A1:HA100)" }
        } }, { "name": "Sheet2", "data": {} }]
    });
    let wide_graph = build_graph(&normalize_snapshot(&wide_book, 0, None));
    assert!(wide_graph.truncated, "wide range sets truncated");
    assert_eq!(wide_graph.formula_count, 1);
}

#[test]
fn build_graph_does_not_mutate_snapshot_and_constants_match_source() {
    let book = make_book();
    let snapshot = normalize_snapshot(&book, 0, None);
    let before = snapshot["worksheets"][0]["data"].to_string();
    let _ = build_graph(&snapshot);
    assert_eq!(snapshot["worksheets"][0]["data"].to_string(), before);
    let source = suite("sheet/js/modules-sheet-advanced/25_audit_graph.js");
    require_text(&source, "var MAX_RANGE_CELLS = 4000;", "range budget");
    require_text(&source, "var MAX_GRAPH_CELLS = 250000;", "graph budget");
    require_text(&source, "var MAX_CYCLES = 40;", "cycle budget");
    require_text(&source, "var CYCLE_BUDGET = 200000;", "cycle step budget");
    assert_eq!(MAX_RANGE_CELLS, 4000);
    assert_eq!(MAX_GRAPH_CELLS, 250_000);
    assert_eq!(MAX_CYCLES, 40);
    assert_eq!(CYCLE_BUDGET, 200_000);
}
