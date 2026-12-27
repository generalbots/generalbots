//! Focused tests for derived-reference classification in the preserve guard (#4691).

use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{ArrayFormula, CellData, NamedRange, TableConfig, Worksheet};
use std::collections::{HashMap, HashSet};

use super::xlsx_calc_guard::ChangedCells;
use super::xlsx_derived_guard::refusal_for_changed_cells_with;
use super::xlsx_derived_arrays::RawArrayRange;
use super::xlsx_derived_refs::{DerivedContext, RangeBox};

const NAMED_WORKBOOK: &str = concat!(
    r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><definedNames>"#,
    r#"<definedName name="NamedRate">Sheet1!$A$1</definedName>"#,
    r#"<definedName name="Tax">0.2</definedName>"#,
    r#"<definedName name="Dyn">OFFSET(Sheet1!$A$1,0,0)</definedName>"#,
    r#"</definedNames></workbook>"#
);

fn formula_cell(formula: &str) -> CellData {
    let mut cell = CellData::default();
    cell.formula = Some(formula.to_string());
    cell.typed = Some(CellValue::Number(1.0));
    cell.value = Some("1".to_string());
    cell
}

fn literal_cell() -> CellData {
    let mut cell = CellData::default();
    cell.typed = Some(CellValue::Number(3.0));
    cell.value = Some("3".to_string());
    cell
}

fn worksheet(name: &str, data: Vec<(&str, CellData)>) -> Worksheet {
    Worksheet {
        name: name.to_string(),
        data: data
            .into_iter()
            .map(|(key, cell)| (key.to_string(), cell))
            .collect::<HashMap<_, _>>(),
        ..Worksheet::default()
    }
}

fn changed(row: u32, col: u32) -> ChangedCells {
    let mut set = HashSet::new();
    set.insert(("Sheet1".to_string(), row, col));
    set
}

fn guard(
    sheets: &[Worksheet],
    workbook_xml: Option<&str>,
    raw_arrays: &[RawArrayRange],
    root: (u32, u32),
) -> Option<String> {
    let context = DerivedContext::new(sheets, &[], workbook_xml, &[]);
    refusal_for_changed_cells_with(sheets, &changed(root.0, root.1), &context, raw_arrays)
}

#[test]
fn defined_name_range_reaches_formula_and_refuses_unsupported_name() {
    let sheets = vec![worksheet(
        "Sheet1",
        vec![
            ("0,0", literal_cell()),
            ("0,1", formula_cell("=NamedRate*2")),
        ],
    )];
    let refusal = guard(&sheets, Some(NAMED_WORKBOOK), &[], (0, 0))
        .expect("named-range dependency must be refused");
    assert!(refusal.contains("defined name 'NamedRate'"), "{refusal}");

    // Editing a cell outside the named range does not reach the formula.
    let sheets = vec![worksheet(
        "Sheet1",
        vec![
            ("0,0", literal_cell()),
            ("0,1", formula_cell("=NamedRate*2")),
            ("19,0", literal_cell()),
        ],
    )];
    assert_eq!(guard(&sheets, Some(NAMED_WORKBOOK), &[], (19, 0)), None);
}

#[test]
fn defined_name_constants_and_formula_definitions_are_refused_in_closure() {
    let constant = vec![worksheet(
        "Sheet1",
        vec![("0,0", literal_cell()), ("0,1", formula_cell("=A1+Tax"))],
    )];
    let refusal = guard(&constant, Some(NAMED_WORKBOOK), &[], (0, 0))
        .expect("constant name in closure refused");
    assert!(refusal.contains("defined name 'Tax'"), "{refusal}");

    let dynamic_definition = vec![worksheet(
        "Sheet1",
        vec![("0,0", literal_cell()), ("0,1", formula_cell("=A1+Dyn"))],
    )];
    let refusal = guard(&dynamic_definition, Some(NAMED_WORKBOOK), &[], (0, 0))
        .expect("untraceable name in closure refused");
    assert!(refusal.contains("defined name 'Dyn'"), "{refusal}");
    assert!(refusal.contains("traced offline"), "{refusal}");
}

#[test]
fn model_named_ranges_and_plain_formulas_stay_traceable() {
    let sheets = vec![{
        let mut sheet = worksheet(
            "Sheet1",
            vec![
                ("0,0", literal_cell()),
                ("0,1", formula_cell("=Rate*2")),
            ],
        );
        sheet.tables = None;
        sheet
    }];
    let model_names = vec![NamedRange {
        id: "n1".to_string(),
        name: "Rate".to_string(),
        scope: "workbook".to_string(),
        worksheet_index: Some(0),
        start_row: 0,
        start_col: 0,
        end_row: 0,
        end_col: 0,
        comment: None,
    }];
    let context = DerivedContext::new(&sheets, &model_names, None, &[]);
    let refusal = refusal_for_changed_cells_with(&sheets, &changed(0, 0), &context, &[])
        .expect("model named range refused");
    assert!(refusal.contains("defined name 'Rate'"), "{refusal}");

    let plain = vec![worksheet(
        "Sheet1",
        vec![
            ("0,0", literal_cell()),
            ("0,1", formula_cell("=SUM(A:A)+A1*2")),
        ],
    )];
    assert_eq!(guard(&plain, None, &[], (0, 0)), None);
}

#[test]
fn structured_table_references_refuse_closure_and_unknown_tables() {
    let mut sheet = worksheet(
        "Sheet1",
        vec![
            ("0,0", literal_cell()),
            ("0,1", literal_cell()),
            ("1,0", literal_cell()),
            ("1,1", literal_cell()),
            ("2,0", formula_cell("=SUM(Sales[Amount])")),
        ],
    );
    sheet.tables = Some(vec![TableConfig {
        id: "Sales".to_string(),
        name: "Sales".to_string(),
        start_row: 0,
        start_col: 0,
        end_row: 2,
        end_col: 2,
        has_header_row: true,
        columns: Some(vec![
            "Item".to_string(),
            "Amount".to_string(),
            "Total".to_string(),
        ]),
    }]);
    let sheets = vec![sheet];
    let refusal = guard(&sheets, None, &[], (1, 1)).expect("table dependency refused");
    assert!(refusal.contains("structured table reference 'Sales'"), "{refusal}");

    let mut bare = worksheet(
        "Sheet1",
        vec![
            ("0,0", literal_cell()),
            ("0,1", literal_cell()),
            ("1,0", literal_cell()),
            ("1,1", literal_cell()),
            ("1,2", formula_cell("=[@Amount]*2")),
        ],
    );
    bare.tables = Some(vec![TableConfig {
        id: "Sales".to_string(),
        name: "Sales".to_string(),
        start_row: 0,
        start_col: 0,
        end_row: 2,
        end_col: 2,
        has_header_row: true,
        columns: None,
    }]);
    let sheets = vec![bare];
    let refusal = guard(&sheets, None, &[], (1, 1)).expect("row table reference refused");
    assert!(refusal.contains("structured table reference"), "{refusal}");

    let sheets = vec![worksheet(
        "Sheet1",
        vec![
            ("0,0", literal_cell()),
            ("0,1", formula_cell("=A1+SUM(Missing[Amount])")),
        ],
    )];
    let refusal = guard(&sheets, None, &[], (0, 0)).expect("unknown table refused");
    assert!(refusal.contains("structured table reference 'Missing'"), "{refusal}");
}

#[test]
fn dynamic_spill_and_array_formulas_refuse_their_closure() {
    let spill = vec![worksheet(
        "Sheet1",
        vec![("0,0", literal_cell()), ("0,1", formula_cell("=SUM(A1#)"))],
    )];
    let refusal = guard(&spill, None, &[], (0, 0)).expect("spill dependency refused");
    assert!(refusal.contains("spill range operator '#'"), "{refusal}");

    let filter = vec![worksheet(
        "Sheet1",
        vec![
            ("0,0", literal_cell()),
            ("0,1", formula_cell("=FILTER(A1:A3,B1:B3>1)")),
        ],
    )];
    let refusal = guard(&filter, None, &[], (0, 0)).expect("dynamic filter refused");
    assert!(refusal.contains("dynamic array function FILTER"), "{refusal}");

    let mut array_sheet = worksheet(
        "Sheet1",
        vec![
            ("0,0", formula_cell("=A1#")),
            ("1,0", literal_cell()),
        ],
    );
    array_sheet.array_formulas = Some(vec![ArrayFormula {
        id: "a1".to_string(),
        formula: "=A1#".to_string(),
        start_row: 0,
        start_col: 0,
        end_row: 2,
        end_col: 0,
        is_dynamic: true,
    }]);
    let sheets = vec![array_sheet];
    let refusal = guard(&sheets, None, &[], (1, 0)).expect("dynamic array range refused");
    assert!(refusal.contains("dynamic spill or array formula range A1:A3"), "{refusal}");
}

#[test]
fn raw_legacy_array_anchor_stays_editable_while_followers_and_dynamic_ranges_refuse() {
    let range = RangeBox {
        sheet_key: "sheet1".to_string(),
        min_row: 0,
        max_row: 2,
        min_col: 0,
        max_col: 0,
    };
    let legacy = [RawArrayRange {
        range: range.clone(),
        anchor_row: 0,
        anchor_col: 0,
        dynamic: false,
    }];
    let sheets = vec![worksheet(
        "Sheet1",
        vec![("0,0", literal_cell()), ("1,0", literal_cell())],
    )];
    assert_eq!(guard(&sheets, None, &legacy, (0, 0)), None);
    let refusal = guard(&sheets, None, &legacy, (1, 0)).expect("legacy follower refused");
    assert!(refusal.contains("follower of array or spill range A1:A3"), "{refusal}");

    let dynamic = [RawArrayRange {
        range,
        anchor_row: 0,
        anchor_col: 0,
        dynamic: true,
    }];
    let refusal = guard(&sheets, None, &dynamic, (0, 0)).expect("dynamic array anchor refused");
    assert!(refusal.contains("dynamic spill or array range A1:A3"), "{refusal}");
}
