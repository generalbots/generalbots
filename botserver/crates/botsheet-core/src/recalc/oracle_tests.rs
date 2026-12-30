//! #4792 C4 — independent Sheet recalculation oracle fixture.
//!
//! The fixture is computed by `scripts/tests/issue_4792_sheet_recalc_oracle.py`
//! with a separate exact-rational evaluator, never by the Rust formula engine.
//! These tests feed its workbooks into the real `recalculate_workbook` and
//! workbook dependency-graph cascade and compare every cell with the oracle.
use super::*;
use crate::dependency_graph::WorkbookDepGraph;
use crate::engine::value::CellValue;
use crate::types::CellData;
use serde_json::Value;

const FIXTURE: &str = include_str!("../../tests/fixtures/recalc_oracle_4792.json");

fn parse_fixture() -> Value {
    serde_json::from_str(FIXTURE).expect("sheet recalc oracle fixture JSON")
}

fn worksheets_from_fixture(fixture: &Value) -> Vec<Worksheet> {
    let sheets = fixture
        .get("worksheets")
        .and_then(Value::as_array)
        .expect("fixture worksheets");
    sheets
        .iter()
        .map(|sheet| {
            let mut worksheet = Worksheet {
                name: sheet
                    .get("name")
                    .and_then(Value::as_str)
                    .expect("worksheet name")
                    .to_string(),
                ..Worksheet::default()
            };
            let cells = sheet
                .get("cells")
                .and_then(Value::as_array)
                .expect("worksheet cells");
            for cell in cells {
                let row = cell.get("row").and_then(Value::as_u64).expect("cell row") as u32;
                let col = cell.get("col").and_then(Value::as_u64).expect("cell col") as u32;
                let mut data = CellData::default();
                if let Some(value) = cell.get("value").and_then(Value::as_str) {
                    data.value = Some(value.to_string());
                    data.typed = Some(CellValue::parse(value));
                } else if let Some(formula) = cell.get("formula").and_then(Value::as_str) {
                    data.formula = Some(formula.to_string());
                    data.value = None;
                    data.typed = Some(CellValue::Empty);
                }
                worksheet.data.insert(format!("{row},{col}"), data);
            }
            worksheet
        })
        .collect()
}

fn assert_values(worksheets: &[Worksheet], expected: &Value, phase: &str) {
    let expected_sheets = expected.as_object().expect("expected worksheet map");
    assert_eq!(worksheets.len(), expected_sheets.len(), "{phase} worksheet count");
    for worksheet in worksheets {
        let expected_cells = expected_sheets
            .get(&worksheet.name)
            .and_then(Value::as_object)
            .expect("expected worksheet cells");
        assert_eq!(
            worksheet.data.len(),
            expected_cells.len(),
            "{phase} {} cell count",
            worksheet.name
        );
        for (key, expected_value) in expected_cells {
            let actual = worksheet
                .data
                .get(key)
                .and_then(|cell| cell.value.as_deref());
            assert_eq!(
                actual,
                expected_value.as_str(),
                "{phase} {}!{key}",
                worksheet.name
            );
        }
    }
}

#[test]
fn recalculate_workbook_matches_independent_oracle_for_sum_average_and_chains() {
    let fixture = parse_fixture();
    let mut worksheets = worksheets_from_fixture(&fixture);
    assert!(needs_recalculation(&worksheets), "fixture starts uncached");
    let updated = recalculate_workbook(&mut worksheets);
    assert!(updated > 0, "uncached formulas must be evaluated");
    assert_values(
        &worksheets,
        &fixture["expected"]["initial"],
        "initial recalculation",
    );
    assert!(!needs_recalculation(&worksheets), "all caches are populated");
    let formula_count = worksheets
        .iter()
        .flat_map(|worksheet| worksheet.data.values())
        .filter(|cell| cell.formula.is_some())
        .count();
    assert_eq!(formula_count, 10, "fixture keeps every formula after recalc");
}

#[test]
fn edit_cascade_matches_independent_oracle_across_worksheets() {
    let fixture = parse_fixture();
    let mut worksheets = worksheets_from_fixture(&fixture);
    recalculate_workbook(&mut worksheets);

    let edit = &fixture["edit"];
    let sheet_name = edit
        .get("worksheet")
        .and_then(Value::as_str)
        .expect("edit worksheet");
    let sheet_index = worksheets
        .iter()
        .position(|worksheet| worksheet.name == sheet_name)
        .expect("edited worksheet");
    let row = edit.get("row").and_then(Value::as_u64).expect("edit row") as u32;
    let col = edit.get("col").and_then(Value::as_u64).expect("edit col") as u32;
    let value = edit
        .get("value")
        .and_then(Value::as_str)
        .expect("edit value");
    let cell = worksheets[sheet_index]
        .data
        .get_mut(&format!("{row},{col}"))
        .expect("edited cell exists");
    cell.value = Some(value.to_string());
    cell.typed = Some(CellValue::parse(value));
    cell.formula = None;

    let mut graph = WorkbookDepGraph::build(&worksheets);
    graph.on_edit(&worksheets, sheet_index, &[(row, col)]);
    let outcome = graph.recalc_cascade_typed(&mut worksheets, sheet_index, &[(row, col)], 1000);
    assert!(
        outcome.is_complete(),
        "oracle fixture must not hit cap or cycles: {outcome:?}"
    );
    assert_eq!(
        outcome.evaluated, 10,
        "every dependent formula in Data and Summary must be recalculated"
    );
    assert_values(
        &worksheets,
        &fixture["expected"]["after_edit"],
        "after edit cascade",
    );
}
