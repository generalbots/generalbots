//! #4842 — portable planner rules for linked chart caches and workbook cells.

use std::collections::BTreeMap;

use super::{
    parse_chart_binding_formula, plan_chart_binding_updates, ChartBindingChart,
    ChartBindingOutcome, ChartBindingRefusalKind, ChartBindingSeries, ChartBindingWorkbook,
    ChartCellEdit,
};

fn workbook(cells: &[(&str, Option<f64>)]) -> BTreeMap<String, ChartBindingWorkbook> {
    let mut sheet = BTreeMap::new();
    for (cell, value) in cells {
        sheet.insert((*cell).to_string(), *value);
    }
    let mut sheets = BTreeMap::new();
    sheets.insert("Data".to_string(), sheet);
    let mut workbooks = BTreeMap::new();
    workbooks.insert(
        "ppt/embeddings/book.xlsx".to_string(),
        ChartBindingWorkbook { sheets },
    );
    workbooks
}

fn chart(id: &str, desired: [f64; 2]) -> ChartBindingChart {
    ChartBindingChart {
        chart_id: id.to_string(),
        workbook_part: Some("ppt/embeddings/book.xlsx".to_string()),
        series: vec![ChartBindingSeries {
            series_index: 0,
            point_ids: vec![0, 1],
            cached_values: vec![10.0, 20.0],
            desired_values: desired.to_vec(),
            formula: Some("Data!$B$2:$B$3".to_string()),
        }],
    }
}

#[test]
fn formula_parser_matches_sheets_a1_syntax_and_refuses_names_or_rectangles() {
    assert_eq!(
        parse_chart_binding_formula("Data!$B$2:$B$3"),
        Ok((Some("Data".to_string()), vec!["B2".to_string(), "B3".to_string()]))
    );
    assert_eq!(
        parse_chart_binding_formula("'Bob''s Sheet'!C2"),
        Ok((Some("Bob's Sheet".to_string()), vec!["C2".to_string()]))
    );
    assert_eq!(
        parse_chart_binding_formula("B2:B4"),
        Ok((None, vec!["B2".to_string(), "B3".to_string(), "B4".to_string()]))
    );
    assert!(parse_chart_binding_formula("Data!A1:B2").is_err());
    assert!(parse_chart_binding_formula("Data!Sales").is_err());
    assert!(parse_chart_binding_formula("Data!$B$2,$B$5").is_err());
    assert!(parse_chart_binding_formula("Data!XFE1").is_err());
    assert!(parse_chart_binding_formula("").is_err());
}

#[test]
fn plans_chart_cache_and_cell_edit_together() {
    let outcome = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0])],
        &workbook(&[("B2", Some(10.0)), ("B3", Some(20.0))]),
    );
    let ChartBindingOutcome::Staged(plan) = outcome else {
        panic!("expected staged plan");
    };
    assert_eq!(plan.cache_edits.len(), 1);
    assert_eq!(plan.cache_edits[0].point_id, 1);
    assert_eq!(plan.cache_edits[0].desired_value, 35.0);
    assert_eq!(
        plan.cell_edits,
        vec![ChartCellEdit {
            workbook_part: "ppt/embeddings/book.xlsx".to_string(),
            sheet: "Data".to_string(),
            cell: "B3".to_string(),
            expected_value: 20.0,
            desired_value: 35.0,
        }]
    );
    assert!(plan.verified_noops.is_empty());
}

#[test]
fn unchanged_and_already_requested_workbook_values_are_valid_noops() {
    let unchanged = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 20.0])],
        &workbook(&[("B2", Some(10.0)), ("B3", Some(20.0))]),
    );
    assert_eq!(unchanged, ChartBindingOutcome::Unchanged);

    let already = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0])],
        &workbook(&[("B2", Some(10.0)), ("B3", Some(35.0))]),
    );
    let ChartBindingOutcome::Staged(plan) = already else {
        panic!("already-synced workbook must still stage the cache edit");
    };
    assert!(plan.cell_edits.is_empty());
    assert_eq!(plan.verified_noops.len(), 1);
    assert_eq!(plan.verified_noops[0].cell, "B3");
    assert_eq!(plan.verified_noops[0].value, 35.0);
}

#[test]
fn rejects_conflicting_shared_cells_and_deduplicates_equal_assignments() {
    let conflict = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0]), chart("chart2", [10.0, 40.0])],
        &workbook(&[("B2", Some(10.0)), ("B3", Some(20.0))]),
    );
    match conflict {
        ChartBindingOutcome::Unsupported(refusal) => {
            assert_eq!(refusal.kind, ChartBindingRefusalKind::Conflict);
            assert!(refusal.detail.contains("B3"), "{}", refusal.detail);
        }
        other => panic!("expected conflict, got {other:?}"),
    }
    let same = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0]), chart("chart2", [10.0, 35.0])],
        &workbook(&[("B2", Some(10.0)), ("B3", Some(20.0))]),
    );
    let ChartBindingOutcome::Staged(plan) = same else {
        panic!("equal shared assignments must be compatible");
    };
    assert_eq!(plan.cache_edits.len(), 2);
    assert_eq!(plan.cell_edits.len(), 1);
    assert_eq!(plan.cell_edits[0].cell, "B3");
}

#[test]
fn refuses_missing_destination_unverifiable_cell_and_value_mismatch() {
    let missing = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0])],
        &workbook(&[("B2", Some(10.0))]),
    );
    assert!(matches!(
        missing,
        ChartBindingOutcome::Unsupported(refusal)
            if refusal.kind == ChartBindingRefusalKind::MissingDestination
    ));
    let unverifiable = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0])],
        &workbook(&[("B2", Some(10.0)), ("B3", None)]),
    );
    assert!(matches!(
        unverifiable,
        ChartBindingOutcome::Unsupported(refusal)
            if refusal.kind == ChartBindingRefusalKind::UnverifiableCell
    ));
    let mismatch = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0])],
        &workbook(&[("B2", Some(10.0)), ("B3", Some(99.0))]),
    );
    assert!(matches!(
        mismatch,
        ChartBindingOutcome::Unsupported(refusal)
            if refusal.kind == ChartBindingRefusalKind::ValueMismatch
    ));
    let missing_book = plan_chart_binding_updates(
        &[chart("chart1", [10.0, 35.0])],
        &BTreeMap::new(),
    );
    assert!(matches!(
        missing_book,
        ChartBindingOutcome::Unsupported(refusal)
            if refusal.kind == ChartBindingRefusalKind::MissingWorkbook
    ));
}

#[test]
fn cache_only_chart_changes_cache_without_workbook_verification() {
    let mut cache_only = chart("chart1", [10.0, 35.0]);
    cache_only.workbook_part = None;
    cache_only.series[0].formula = None;
    let outcome = plan_chart_binding_updates(&[cache_only], &BTreeMap::new());
    let ChartBindingOutcome::Staged(plan) = outcome else {
        panic!("cache-only numeric edit must stage");
    };
    assert_eq!(plan.cache_edits.len(), 1);
    assert!(plan.cell_edits.is_empty());
    assert!(plan.verified_noops.is_empty());
}
