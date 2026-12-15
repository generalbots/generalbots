//! Unit tests for the workbook-wide dependency graph (#3203).

use super::*;
use crate::types::CellData;
use std::collections::HashMap;

fn formula_cell(formula: &str) -> CellData {
    CellData {
        value: Some("stale".to_string()),
        typed: None,
        formula: Some(formula.to_string()),
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn literal_cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn ws(name: &str, cells: &[(&str, CellData)]) -> Worksheet {
    let mut data = HashMap::new();
    for (key, cell) in cells {
        data.insert((*key).to_string(), cell.clone());
    }
    Worksheet {
        name: name.to_string(),
        data,
        ..Worksheet::default()
    }
}

fn value_of(worksheet: &Worksheet, row: u32, col: u32) -> Option<String> {
    worksheet
        .data
        .get(&key_to_string((row, col)))
        .and_then(|cell| cell.value.clone())
}

#[test]
fn extraction_records_qualified_references() {
    assert!(extract_cross_sheet_cells("=Data!A1+1").contains(&("Data".to_string(), (0, 0))));
    assert!(extract_cross_sheet_cells("=Data!$A$1").contains(&("Data".to_string(), (0, 0))));
    let range = extract_cross_sheet_cells("=SUM(Data!A1:A3)");
    assert_eq!(range.len(), 3);
    assert!(range.contains(&("Data".to_string(), (2, 0))));
    // Local references are not cross-sheet references.
    assert!(extract_cross_sheet_cells("=A1+B2").is_empty());
    assert!(extract_cross_sheet_cells("=SUM(A1:A3)").is_empty());
}

#[test]
fn edit_on_one_worksheet_updates_a_dependent_on_another() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("3"))]),
        ws("Sheet2", &[("0,0", formula_cell("=Data!A1*2"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);

    assert_eq!(outcome.evaluated, 1, "only Sheet2!A1 depends on Data!A1");
    assert!(outcome.is_complete());
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("6"));
}

#[test]
fn cross_sheet_range_dependent_updates_on_a_later_row() {
    let mut sheets = vec![
        ws(
            "Data",
            &[("0,0", literal_cell("3")), ("1,0", literal_cell("4"))],
        ),
        ws("Sheet1", &[("0,0", formula_cell("=SUM(Data!A1:A2)"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(1, 0)], 100);

    assert_eq!(outcome.evaluated, 1);
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("7"));
}

#[test]
fn three_worksheet_chain_updates_in_dependency_order() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("5"))]),
        ws("Calc", &[("0,0", formula_cell("=Data!A1*2"))]),
        ws("Dash", &[("0,0", formula_cell("=Calc!A1+1"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);

    assert_eq!(outcome.evaluated, 2);
    assert!(outcome.is_complete());
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("10"));
    // Dash reads the *recalculated* Calc value: order and transitive walk hold.
    assert_eq!(value_of(&sheets[2], 0, 0).as_deref(), Some("11"));
}

#[test]
fn sheet_names_resolve_case_insensitively() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("8"))]),
        ws("Sheet2", &[("0,0", formula_cell("=dAtA!A1+1"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("9"));
}

#[test]
fn reference_to_a_missing_worksheet_stays_ref() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("1"))]),
        ws("Sheet1", &[("0,0", formula_cell("=Missing!A1"))]),
    ];
    if let Some(cell) = sheets[1].data.get_mut("0,0") {
        cell.value = Some("#REF!".to_string());
    }
    let graph = WorkbookDepGraph::build(&sheets);
    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);

    // No worksheet owns the edge, so the edit does not touch the cell…
    assert_eq!(outcome.evaluated, 0);
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("#REF!"));
    // …and the evaluator keeps reporting the reference as unresolved.
    let eval = crate::engine::evaluate_typed_in("=Missing!A1", &sheets, 1).display();
    assert!(eval.contains("REF"), "expected #REF!, got {eval}");
}

#[test]
fn missing_sheet_edge_applies_as_soon_as_the_sheet_exists() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("1"))]),
        ws("Sheet1", &[("0,0", formula_cell("=Late!A1*10"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);
    assert_eq!(
        value_of(&sheets[1], 0, 0).as_deref(),
        Some("stale"),
        "a reference to a missing sheet must not read another sheet"
    );

    sheets.push(ws("Late", &[("0,0", literal_cell("2"))]));
    let graph = WorkbookDepGraph::build(&sheets);
    graph.recalc_cascade_typed(&mut sheets, 2, &[(0, 0)], 100);
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("20"));
}

#[test]
fn cross_sheet_cycle_is_reported_not_hung() {
    let mut sheets = vec![
        ws("Sheet1", &[("0,0", formula_cell("=Sheet2!A1"))]),
        ws("Sheet2", &[("0,0", formula_cell("=Sheet1!A1"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    assert_eq!(graph.cycles().len(), 2, "both ends belong to the cycle");

    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);
    assert_eq!(outcome.evaluated, 0, "cycle members are never evaluated");
    assert_eq!(outcome.skipped_cycles.len(), 2);
    assert!(!outcome.is_complete());
    assert!(!outcome.hit_cap);
    // Values stay untouched instead of looping forever.
    assert_eq!(value_of(&sheets[0], 0, 0).as_deref(), Some("stale"));
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("stale"));
}

#[test]
fn cap_bounds_the_pass_across_worksheets() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("1"))]),
        ws("Calc", &[("0,0", formula_cell("=Data!A1+1"))]),
        ws("Dash", &[("0,0", formula_cell("=Calc!A1+1"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 1);

    assert!(outcome.hit_cap);
    assert_eq!(outcome.evaluated, 1);
    assert_eq!(outcome.skipped_total(), 1);
    let skipped = &outcome.skipped_by_cap[0];
    assert_eq!(skipped.0, "dash", "the refused cell names its worksheet");
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("2"));
    assert_eq!(value_of(&sheets[2], 0, 0).as_deref(), Some("stale"));
}

#[test]
fn on_edit_drops_a_stale_cross_sheet_edge() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("3"))]),
        ws("Sheet2", &[("0,0", formula_cell("=Data!A1*2"))]),
    ];
    let mut graph = WorkbookDepGraph::build(&sheets);
    sheets[1].data.insert("0,0".to_string(), literal_cell("9"));
    graph.on_edit(&sheets, 1, &[(0, 0)]);

    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);
    assert_eq!(outcome.evaluated, 0, "the edge must be gone");
    assert_eq!(value_of(&sheets[1], 0, 0).as_deref(), Some("9"));
}

/// #3704 — a cross-sheet dependent that reads a cycle is not a cycle member.
#[test]
fn cross_sheet_cycle_dependent_outside_the_cycle_is_evaluated() {
    let mut sheets = vec![
        ws("CycleA", &[("0,0", formula_cell("=Sheet2!A1"))]),
        ws("Sheet2", &[("0,0", formula_cell("=CycleA!A1"))]),
        ws("Sheet3", &[("0,0", formula_cell("=CycleA!A1+1"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    assert_eq!(
        graph.cycles(),
        &[
            ("cyclea".to_string(), 0, 0),
            ("sheet2".to_string(), 0, 0)
        ]
    );

    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);
    assert_eq!(outcome.skipped_cycles.len(), 2);
    assert_eq!(
        outcome.evaluated, 1,
        "Sheet3!A1 depends on the cycle but is not cyclic"
    );
}

#[test]
fn formula_count_is_maintained_without_rescanning_cells() {
    let mut sheets = vec![
        ws(
            "Sheet1",
            &[
                ("0,0", formula_cell("=1")),
                ("0,1", formula_cell("=A1+1")),
                ("0,2", literal_cell("9")),
            ],
        ),
        ws("Sheet2", &[("0,0", formula_cell("=Sheet1!A1"))]),
    ];
    let mut graph = WorkbookDepGraph::build(&sheets);
    assert_eq!(graph.formula_count(), 3);

    // Rewriting a formula cell as a literal removes exactly one formula.
    sheets[0].data.insert("0,1".to_string(), literal_cell("5"));
    graph.on_edit(&sheets, 0, &[(0, 1)]);
    assert_eq!(graph.formula_count(), 2);
    assert_eq!(
        graph.reachable_dependent_count(&sheets, 0, &[(0, 0)]),
        0,
        "the stale B1 edge is gone, so D1-style dependents do not survive"
    );
}

#[test]
fn cached_graph_reports_when_the_worksheet_set_changed() {
    let mut sheets = vec![
        ws("Data", &[("0,0", literal_cell("1"))]),
        ws("Sheet2", &[("0,0", formula_cell("=Data!A1"))]),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    assert!(graph.covers(&sheets));

    sheets[1].name = "Renamed".to_string();
    assert!(!graph.covers(&sheets), "a rename must invalidate the cache");

    let mut graph = WorkbookDepGraph::build(&sheets);
    sheets.push(ws("Sheet3", &[]));
    assert!(!graph.covers(&sheets), "an inserted sheet must invalidate it");

    sheets.pop();
    sheets.swap(0, 1);
    assert!(!graph.covers(&sheets), "a reorder must invalidate it");
}

#[test]
fn unnamed_worksheets_keep_separate_nodes() {
    let mut sheets = vec![
        ws(
            "",
            &[("0,0", literal_cell("1")), ("0,1", formula_cell("=A1"))],
        ),
        ws(
            "",
            &[("0,0", literal_cell("1")), ("0,1", formula_cell("=A1"))],
        ),
    ];
    let graph = WorkbookDepGraph::build(&sheets);
    let outcome = graph.recalc_cascade_typed(&mut sheets, 0, &[(0, 0)], 100);

    assert_eq!(
        outcome.evaluated, 1,
        "only the edited sheet's B1 depends on A1"
    );
    assert_eq!(value_of(&sheets[0], 0, 1).as_deref(), Some("1"));
    assert_eq!(value_of(&sheets[1], 0, 1).as_deref(), Some("stale"));
}
