//! Unit tests for the edit-time cascade: budget pricing and the workbook walk.

use super::*;
use crate::types::CellData;
use botsheet_core::types::requests::RecalcReport;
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
        .get(&format!("{row},{col}"))
        .and_then(|cell| cell.value.clone())
}

fn graphs_for(worksheets: &[Worksheet]) -> Vec<DepGraph> {
    worksheets.iter().map(DepGraph::build).collect()
}

#[test]
fn recalc_budget_refuses_over_budget_cascade() {
    let result = guard_recalc_budget(5_000_000, 200_000, 1, 200_000);
    assert!(result.is_err(), "a full-workbook fan-out must be refused");
    if let Err((status, body)) = result {
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let message = body.0["error"].as_str().unwrap_or("");
        assert!(message.contains("Recalculation refused"));
        assert!(message.contains("too many dependent formulas"));
    }
}

#[test]
fn recalc_budget_saturates_on_extreme_input() {
    let result = guard_recalc_budget(u64::MAX, u64::MAX, u64::MAX, u64::MAX);
    assert!(
        result.is_err(),
        "saturating inputs must refuse, never panic"
    );
    if let Err((status, body)) = result {
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.0["error"]
            .as_str()
            .unwrap_or("")
            .contains("Recalculation refused"));
    }
    assert!(
        guard_recalc_budget(0, 0, 0, 0).is_ok(),
        "an empty sheet has nothing to refuse"
    );
}

#[test]
fn preflight_prices_the_per_sheet_fast_path() {
    let worksheet = ws(
        "Sheet1",
        &[
            ("0,0", formula_cell("=5")),
            ("0,1", formula_cell("=A1+1")),
            ("0,2", formula_cell("=10")),
        ],
    );

    let result = preflight_recalc(&worksheet, &[(0, 0)]);
    assert!(result.is_ok(), "small cascade must pass the budget");
    if let Ok(estimate) = result {
        assert_eq!(estimate.cells_to_evaluate, 2);
        assert_eq!(estimate.estimated_bytes, 2 * RECALC_BYTES_PER_CELL);
        assert!(estimate.incremental);
        let budget = MemoryBudget::for_tier(WorkbookTier::Small);
        assert!(estimate.estimated_bytes <= budget.max_recalc_bytes);
    }
}

#[test]
fn preflight_counts_dependents_on_other_worksheets() {
    let worksheets = vec![
        ws("Data", &[("0,0", literal_cell("3"))]),
        ws("Sheet2", &[("0,0", formula_cell("=Data!A1*2"))]),
    ];
    let workbook = WorkbookDepGraph::build(&worksheets);

    // The per-sheet estimate sees no dependent on Data; it prices the edited
    // root itself (the cell that was just written), never the foreign formula.
    let local = preflight_recalc(&worksheets[0], &[(0, 0)]);
    assert!(matches!(local, Ok(ref estimate) if estimate.cells_to_evaluate == 1));
    // …the workbook estimate prices the cross-sheet dependent.
    let workbook_estimate = preflight_recalc_workbook(&worksheets, Some(&workbook), 0, &[(0, 0)]);
    // The workbook estimate adds the foreign dependent to the edited root.
    assert!(matches!(
        workbook_estimate,
        Ok(ref estimate) if estimate.cells_to_evaluate == 2
    ));
}

#[test]
fn edit_cascades_to_a_dependent_on_another_worksheet() {
    let mut worksheets = vec![
        ws("Data", &[("0,0", literal_cell("3"))]),
        ws("Sheet2", &[("0,0", formula_cell("=Data!A1*2"))]),
    ];
    let mut graphs = graphs_for(&worksheets);
    let mut workbook = WorkbookDepGraph::build(&worksheets);

    let outcome = recalc_after_edit(
        &mut worksheets,
        &mut graphs,
        0,
        &[(0, 0)],
        100,
        Some(&mut workbook),
    );

    assert!(matches!(outcome, CascadeOutcome::Workbook(_)));
    assert_eq!(value_of(&worksheets[1], 0, 0).as_deref(), Some("6"));
}

#[test]
fn single_worksheet_workbook_keeps_the_per_sheet_pass() {
    let mut worksheets = vec![ws(
        "Sheet1",
        &[("0,0", literal_cell("2")), ("0,1", formula_cell("=A1*3"))],
    )];
    let mut graphs = graphs_for(&worksheets);

    let outcome = recalc_after_edit(&mut worksheets, &mut graphs, 0, &[(0, 0)], 100, None);
    let evaluated = match outcome {
        CascadeOutcome::Sheet(outcome) => outcome.evaluated,
        CascadeOutcome::Workbook(outcome) => outcome.evaluated,
    };

    assert_eq!(evaluated, 1);
    assert_eq!(value_of(&worksheets[0], 0, 1).as_deref(), Some("6"));
}

#[test]
fn three_worksheet_chain_updates_in_order() {
    let mut worksheets = vec![
        ws("Data", &[("0,0", literal_cell("5"))]),
        ws("Calc", &[("0,0", formula_cell("=Data!A1*2"))]),
        ws("Dash", &[("0,0", formula_cell("=Calc!A1+1"))]),
    ];
    let mut graphs = graphs_for(&worksheets);
    let mut workbook = WorkbookDepGraph::build(&worksheets);

    recalc_after_edit(
        &mut worksheets,
        &mut graphs,
        0,
        &[(0, 0)],
        100,
        Some(&mut workbook),
    );

    assert_eq!(value_of(&worksheets[1], 0, 0).as_deref(), Some("10"));
    assert_eq!(value_of(&worksheets[2], 0, 0).as_deref(), Some("11"));
}

#[test]
fn cap_reports_the_refused_foreign_cell_with_its_sheet() {
    let mut worksheets = vec![
        ws("Data", &[("0,0", literal_cell("1"))]),
        ws("Calc", &[("0,0", formula_cell("=Data!A1+1"))]),
        ws("Dash", &[("0,0", formula_cell("=Calc!A1+1"))]),
    ];
    let mut graphs = graphs_for(&worksheets);
    let mut workbook = WorkbookDepGraph::build(&worksheets);

    let outcome = recalc_after_edit(
        &mut worksheets,
        &mut graphs,
        0,
        &[(0, 0)],
        1,
        Some(&mut workbook),
    );

    assert!(
        matches!(outcome, CascadeOutcome::Workbook(_)),
        "the cap must be reported by the workbook pass"
    );
    if let CascadeOutcome::Workbook(outcome) = outcome {
        assert!(outcome.hit_cap);
        assert_eq!(outcome.evaluated, 1);
        let report = RecalcReport::from_workbook_outcome(&outcome, &worksheets, "Data");
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.skipped[0].sheet.as_deref(), Some("Dash"));
        assert_eq!(report.skipped[0].key, "0,0");
    }
}

#[test]
fn cross_sheet_cycle_is_reported_not_hung() {
    let mut worksheets = vec![
        ws("Sheet1", &[("0,0", formula_cell("=Sheet2!A1"))]),
        ws("Sheet2", &[("0,0", formula_cell("=Sheet1!A1"))]),
    ];
    let mut graphs = graphs_for(&worksheets);
    let mut workbook = WorkbookDepGraph::build(&worksheets);

    let outcome = recalc_after_edit(
        &mut worksheets,
        &mut graphs,
        0,
        &[(0, 0)],
        100,
        Some(&mut workbook),
    );

    assert!(
        matches!(outcome, CascadeOutcome::Workbook(_)),
        "the cycle spans two worksheets"
    );
    if let CascadeOutcome::Workbook(outcome) = outcome {
        assert_eq!(outcome.evaluated, 0);
        assert_eq!(outcome.skipped_cycles.len(), 2);
        assert!(!outcome.is_complete());
    }
    assert_eq!(value_of(&worksheets[0], 0, 0).as_deref(), Some("stale"));
    assert_eq!(value_of(&worksheets[1], 0, 0).as_deref(), Some("stale"));
    // The cycle spans two worksheets, so no per-sheet graph can see it: the
    // cached local graph stays acyclic and only the workbook outcome reports
    // the two skipped cells.
    assert_eq!(graphs[0].cycles().len(), 0);
}

#[test]
fn missing_sheet_reference_keeps_ref_and_is_not_recalculated() {
    let mut worksheets = vec![
        ws("Data", &[("0,0", literal_cell("1"))]),
        ws("Sheet1", &[("0,0", formula_cell("=Missing!A1*2"))]),
    ];
    if let Some(cell) = worksheets[1].data.get_mut("0,0") {
        cell.value = Some("#REF!".to_string());
    }
    let mut graphs = graphs_for(&worksheets);
    let mut workbook = WorkbookDepGraph::build(&worksheets);

    let outcome = recalc_after_edit(
        &mut worksheets,
        &mut graphs,
        0,
        &[(0, 0)],
        100,
        Some(&mut workbook),
    );
    let evaluated = match outcome {
        CascadeOutcome::Workbook(outcome) => outcome.evaluated,
        CascadeOutcome::Sheet(outcome) => outcome.evaluated,
    };

    assert_eq!(evaluated, 0, "no worksheet owns the missing-sheet edge");
    assert_eq!(value_of(&worksheets[1], 0, 0).as_deref(), Some("#REF!"));
}

/// #3231: a paste or block write answers with the same recalculation report as
/// a single cell update, so a batch that exceeds the cap names the stale cells.
#[test]
fn batch_response_carries_the_skipped_cells() {
    let outcome = RecalcOutcome {
        evaluated: 2,
        skipped_by_cap: vec![(3, 1)],
        skipped_cycles: Vec::new(),
        hit_cap: true,
    };

    let response = batch_response(
        "sheet-1".to_string(),
        "Pasted 4 cells".to_string(),
        &outcome,
    );
    let json = serde_json::to_value(&response).unwrap_or_default();

    assert_eq!(json["id"], serde_json::json!("sheet-1"));
    assert_eq!(json["success"], serde_json::json!(true));
    assert_eq!(json["recalc"]["evaluated"], serde_json::json!(2));
    assert_eq!(json["recalc"]["hit_cap"], serde_json::json!(true));
    assert_eq!(
        json["recalc"]["skipped"][0]["key"],
        serde_json::json!("3,1")
    );
    assert_eq!(
        json["recalc"]["skipped"][0]["reason"],
        serde_json::json!("cap")
    );
}
