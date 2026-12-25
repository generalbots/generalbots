//! Package-level acceptance gaps for X02, X03, X04 and X05.

use super::xlsx_acceptance_fixture::*;
use crate::handlers::cascade::{recalc_after_edit, CascadeOutcome};
use crate::types::{CellData, Spreadsheet};
use botsheet_core::dependency_graph::{DepGraph, WorkbookDepGraph};
use botsheet_core::engine::value::CellValue;

const AUTO_CALC: &str = r#"<calcPr calcId="124519" fullCalcOnLoad="1"/>"#;
const MANUAL_CALC: &str = r#"<calcPr calcId="124519" calcMode="manual"/>"#;

const FORMULA_SHEET1: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    r#"<row r="2"><c r="B2"><v>7</v></c>"#,
    r#"<c r="C2"><f>$B$2*2</f><v>14</v></c>"#,
    r#"<c r="D2"><f>3*4</f><v>12</v></c>"#,
    r#"<c r="E2"><v>5</v></c></row>"#,
    r#"</sheetData></worksheet>"#
);

const FORMULA_SHEET2: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
    r#"<row r="1"><c r="A1"><f>Sheet1!C2+1</f><v>15</v></c></row>"#,
    r#"</sheetData></worksheet>"#
);

fn formula_fixture(calc_pr: &str) -> Vec<u8> {
    package(
        &["Sheet1", "Sheet2"],
        &[FORMULA_SHEET1, FORMULA_SHEET2],
        None,
        "",
        calc_pr,
        &[],
    )
}

fn recalc_edit(sheet: &mut Spreadsheet, ws: usize, row: u32, col: u32) {
    let mut graphs: Vec<DepGraph> = sheet.worksheets.iter().map(DepGraph::build).collect();
    let mut workbook = WorkbookDepGraph::build(&sheet.worksheets);
    let outcome = recalc_after_edit(
        &mut sheet.worksheets,
        &mut graphs,
        ws,
        &[(row, col)],
        1_000,
        Some(&mut workbook),
    );
    assert!(
        matches!(outcome, CascadeOutcome::Workbook(_)),
        "multi-sheet cascade must cover the workbook"
    );
}

#[test]
fn x05_recalculates_exact_dependencies_and_keeps_independent_cache_bytes() {
    let bytes = formula_fixture(AUTO_CALC);
    let mut sheet = import(&bytes);
    assert_eq!(number_at(&sheet, 0, "1,1"), 7.0);
    assert_eq!(number_at(&sheet, 0, "1,2"), 14.0);
    assert_eq!(number_at(&sheet, 0, "1,3"), 12.0);
    assert_eq!(number_at(&sheet, 1, "0,0"), 15.0);

    set_number(&mut sheet, 0, "1,1", 9.0);
    recalc_edit(&mut sheet, 0, 1, 1);
    assert_eq!(number_at(&sheet, 0, "1,2"), 18.0);
    assert_eq!(number_at(&sheet, 0, "1,3"), 12.0);
    assert_eq!(number_at(&sheet, 1, "0,0"), 19.0);

    let produced = crate::storage::produce_xlsx(&sheet).expect("preserve save");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    let sheet1 = part_text(&produced.bytes, "xl/worksheets/sheet1.xml");
    let sheet2 = part_text(&produced.bytes, "xl/worksheets/sheet2.xml");
    assert!(sheet1.contains(r#"<c r="B2"><v>9</v></c>"#), "{sheet1}");
    assert!(
        sheet1.contains(r#"<c r="C2"><f>$B$2*2</f><v>18</v></c>"#),
        "absolute reference and refreshed cache: {sheet1}"
    );
    assert!(
        sheet1.contains(r#"<c r="D2"><f>3*4</f><v>12</v></c>"#),
        "independent formula cache stays byte-identical: {sheet1}"
    );
    assert!(
        sheet2.contains(r#"<c r="A1"><f>Sheet1!C2+1</f><v>19</v></c>"#),
        "cross-sheet dependent cache refreshed: {sheet2}"
    );
    assert_eq!(
        part_text(&produced.bytes, "xl/workbook.xml"),
        part_text(&bytes, "xl/workbook.xml"),
        "calculation mode stays byte-identical"
    );

    let reopened = import(&produced.bytes);
    assert_eq!(number_at(&reopened, 0, "1,1"), 9.0);
    assert_eq!(number_at(&reopened, 0, "1,2"), 18.0);
    assert_eq!(number_at(&reopened, 0, "1,3"), 12.0);
    assert_eq!(number_at(&reopened, 1, "0,0"), 19.0);
}

#[test]
fn x05_manual_mode_preserves_flag_and_refreshes_recalculated_caches() {
    let bytes = formula_fixture(MANUAL_CALC);
    let mut recalculated = import(&bytes);
    set_number(&mut recalculated, 0, "1,1", 9.0);
    recalc_edit(&mut recalculated, 0, 1, 1);
    assert_eq!(number_at(&recalculated, 0, "1,2"), 18.0);
    let produced = crate::storage::produce_xlsx(&recalculated)
        .expect("manual mode save/export must produce an artifact");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    assert_eq!(
        part_text(&produced.bytes, "xl/workbook.xml"),
        part_text(&bytes, "xl/workbook.xml"),
        "manual calculation flag stays intact"
    );
    let sheet1 = part_text(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet1.contains(r#"<c r="B2"><v>9</v></c>"#), "{sheet1}");
    assert!(
        sheet1.contains(r#"<c r="C2"><f>$B$2*2</f><v>18</v></c>"#),
        "dependent cache refreshed in manual mode: {sheet1}"
    );
    assert!(
        sheet1.contains(r#"<c r="D2"><f>3*4</f><v>12</v></c>"#),
        "independent formula cache stays byte-identical: {sheet1}"
    );
    assert!(
        part_text(&produced.bytes, "xl/worksheets/sheet2.xml")
            .contains(r#"<c r="A1"><f>Sheet1!C2+1</f><v>19</v></c>"#),
        "cross-sheet dependent cache refreshed in manual mode"
    );
    let reopened = import(&produced.bytes);
    assert_eq!(number_at(&reopened, 0, "1,1"), 9.0);
    assert_eq!(number_at(&reopened, 0, "1,2"), 18.0);
    assert_eq!(number_at(&reopened, 0, "1,3"), 12.0);
    assert_eq!(number_at(&reopened, 1, "0,0"), 19.0);

    let mut safe = import(&bytes);
    set_number(&mut safe, 0, "1,4", 6.0);
    let saved = crate::storage::produce_xlsx(&safe).expect("independent literal edit in manual mode");
    assert_eq!(saved.plan, crate::storage::XlsxPlan::Preserve);
    assert_eq!(
        part_text(&saved.bytes, "xl/workbook.xml"),
        part_text(&bytes, "xl/workbook.xml"),
        "manual calculation flag stays intact"
    );
    let sheet1 = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(sheet1.contains(r#"<c r="E2"><v>6</v></c>"#), "{sheet1}");
    assert!(
        sheet1.contains(r#"<c r="C2"><f>$B$2*2</f><v>14</v></c>"#),
        "authored formula cache stays intact: {sheet1}"
    );
    assert!(
        part_text(&saved.bytes, "xl/worksheets/sheet2.xml")
            .contains(r#"<c r="A1"><f>Sheet1!C2+1</f><v>15</v></c>"#),
        "authored cross-sheet cache stays intact"
    );
    let reopened = import(&saved.bytes);
    assert_eq!(number_at(&reopened, 0, "1,4"), 6.0);
    assert_eq!(number_at(&reopened, 0, "1,2"), 14.0);
    assert_eq!(number_at(&reopened, 1, "0,0"), 15.0);

    let mut formula_edit = import(&bytes);
    let cell = formula_edit.worksheets[0]
        .data
        .get_mut("1,2")
        .expect("C2");
    cell.formula = Some("=$B$2*3".to_string());
    cell.typed = Some(CellValue::Number(21.0));
    cell.value = Some("21".to_string());
    recalc_edit(&mut formula_edit, 0, 1, 2);
    let saved = crate::storage::produce_xlsx(&formula_edit)
        .expect("manual mode formula edit must produce an artifact");
    assert_eq!(
        part_text(&saved.bytes, "xl/workbook.xml"),
        part_text(&bytes, "xl/workbook.xml"),
        "manual calculation flag stays intact after formula edit"
    );
    let sheet1 = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        sheet1.contains(r#"<c r="C2"><f>$B$2*3</f><v>21</v></c>"#),
        "edited formula stays live with refreshed cache: {sheet1}"
    );
    assert!(
        part_text(&saved.bytes, "xl/worksheets/sheet2.xml")
            .contains(r#"<c r="A1"><f>Sheet1!C2+1</f><v>22</v></c>"#),
        "formula dependents refreshed in manual mode"
    );
}

#[test]
fn x05_cycle_and_missing_sheet_refuse_preservation_without_touching_source() {
    let cycle_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>A1+C1</f><v>4</v></c>"#,
        r#"<c r="C1"><f>B1+1</f><v>5</v></c></row></sheetData></worksheet>"#
    );
    let bytes = package(&["Sheet1"], &[cycle_xml], None, "", AUTO_CALC, &[]);
    let mut sheet = import(&bytes);
    set_number(&mut sheet, 0, "0,0", 2.0);
    let error = crate::storage::produce_xlsx(&sheet).expect_err("cycle must refuse save");
    assert!(error.contains("cycle"), "{error}");
    assert_eq!(sheet.source_bytes.as_deref(), Some(bytes.as_slice()));

    let missing_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><f>A1+Gone!A1</f><v>2</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let bytes = package(&["Sheet1"], &[missing_xml], None, "", AUTO_CALC, &[]);
    let mut sheet = import(&bytes);
    set_number(&mut sheet, 0, "0,0", 2.0);
    let error = crate::storage::produce_xlsx(&sheet).expect_err("missing sheet must refuse save");
    assert!(error.contains("missing worksheet 'Gone'"), "{error}");
    assert_eq!(sheet.source_bytes.as_deref(), Some(bytes.as_slice()));
}

#[test]
fn x03_shared_string_cow_and_literal_equals_text_round_trip() {
    let shared = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="1">"#,
        r#"<si><t>Shared</t></si></sst>"#
    );
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>0</v></c>"#,
        r#"<c r="C1"><v>3</v></c></row></sheetData></worksheet>"#
    );
    let bytes = package(&["Sheet1"], &[sheet_xml], Some(shared), "", AUTO_CALC, &[]);
    let mut sheet = import(&bytes);
    assert_eq!(text_at(&sheet, 0, "0,0"), "Shared");
    assert_eq!(text_at(&sheet, 0, "0,1"), "Shared");

    set_text(&mut sheet, 0, "0,0", "=SUM(B1)");
    let produced = crate::storage::produce_xlsx(&sheet).expect("literal text save");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    let saved_shared = part_text(&produced.bytes, "xl/sharedStrings.xml");
    assert!(
        saved_shared.contains("<si><t>Shared</t></si>"),
        "original entry stays byte-identical: {saved_shared}"
    );
    assert!(
        saved_shared.contains(r#"<si><t xml:space="preserve">=SUM(B1)</t></si>"#),
        "copy-on-write entry appended: {saved_shared}"
    );
    assert!(saved_shared.contains(r#"uniqueCount="2""#), "{saved_shared}");
    assert!(saved_shared.contains(r#"count="2""#), "{saved_shared}");
    let saved_sheet = part_text(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        saved_sheet.contains(r#"<c r="A1" t="s"><v>1</v></c>"#),
        "edited cell points at copied entry: {saved_sheet}"
    );
    assert!(
        saved_sheet.contains(r#"<c r="B1" t="s"><v>0</v></c>"#),
        "other cell keeps original entry bytes: {saved_sheet}"
    );
    assert!(saved_sheet.contains(r#"<c r="C1"><v>3</v></c>"#), "{saved_sheet}");
    assert!(!saved_sheet.contains("<f>"), "literal text is not a formula: {saved_sheet}");

    let reopened = import(&produced.bytes);
    let a1 = &reopened.worksheets[0].data["0,0"];
    assert!(a1.formula.is_none(), "literal starting with = stays text");
    assert_eq!(text_at(&reopened, 0, "0,0"), "=SUM(B1)");
    assert_eq!(text_at(&reopened, 0, "0,1"), "Shared");
    assert_eq!(number_at(&reopened, 0, "0,2"), 3.0);
}

#[test]
fn x03_shared_count_reconciles_without_appending_entries() {
    let shared = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2">"#,
        r#"<si><t>Alpha</t></si><si><t>Beta</t></si></sst>"#
    );
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c>"#,
        r#"<c r="C1"><v>3</v></c></row></sheetData></worksheet>"#
    );
    let bytes = package(&["Sheet1"], &[sheet_xml], Some(shared), "", AUTO_CALC, &[]);

    let mut removed = import(&bytes);
    set_number(&mut removed, 0, "0,0", 5.0);
    let saved = crate::storage::produce_xlsx(&removed).expect("reference removal save");
    let saved_shared = part_text(&saved.bytes, "xl/sharedStrings.xml");
    assert_eq!(
        saved_shared,
        shared.replacen(r#"count="2""#, r#"count="1""#, 1),
        "count drops without touching entries or uniqueCount"
    );
    let saved_sheet = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(saved_sheet.contains(r#"<c r="A1"><v>5</v></c>"#), "{saved_sheet}");
    assert!(saved_sheet.contains(r#"<c r="B1" t="s"><v>1</v></c>"#), "{saved_sheet}");

    let mut added = import(&bytes);
    set_text(&mut added, 0, "0,2", "Beta");
    let saved = crate::storage::produce_xlsx(&added).expect("reuse existing entry save");
    let saved_shared = part_text(&saved.bytes, "xl/sharedStrings.xml");
    assert_eq!(
        saved_shared,
        shared.replacen(r#"count="2""#, r#"count="3""#, 1),
        "count rises when reusing an existing entry without append"
    );
    let saved_sheet = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(saved_sheet.contains(r#"<c r="C1" t="s"><v>1</v></c>"#), "{saved_sheet}");
    assert!(saved_sheet.contains(r#"<c r="A1" t="s"><v>0</v></c>"#), "{saved_sheet}");
}

#[test]
fn x02_single_numeric_patch_changes_only_b2_and_cold_reopen_reads_it() {
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<dimension ref="A1:C2"/><sheetData><row r="1"><c r="A1"><v>1.2E-5</v></c></row>"#,
        r#"<row r="2"><c r="B2" s="4"><v>7</v></c><c r="C2"><v>1.2E-5</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let bytes = package(&["Sheet1"], &[sheet_xml], None, "", AUTO_CALC, &[]);
    let mut sheet = import(&bytes);
    set_number(&mut sheet, 0, "1,1", 9.0);
    let produced = crate::storage::produce_xlsx(&sheet).expect("single numeric patch");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    let expected_sheet = sheet_xml.replace(
        r#"<c r="B2" s="4"><v>7</v></c>"#,
        r#"<c r="B2" s="4"><v>9</v></c>"#,
    );
    assert_eq!(
        part_text(&produced.bytes, "xl/worksheets/sheet1.xml"),
        expected_sheet,
        "the whole worksheet differs only in B2's value"
    );
    for name in [
        "xl/workbook.xml",
        "xl/_rels/workbook.xml.rels",
        "xl/styles.xml",
        "[Content_Types].xml",
    ] {
        assert_eq!(part(&produced.bytes, name), part(&bytes, name), "{name} changed");
    }

    let reopened = import(&produced.bytes);
    assert_eq!(number_at(&reopened, 0, "1,1"), 9.0);
    assert!((number_at(&reopened, 0, "0,0") - 1.2e-5).abs() < 1e-20);
    assert!((number_at(&reopened, 0, "1,2") - 1.2e-5).abs() < 1e-20);
}

#[test]
fn x04_inserting_and_clearing_b2_preserves_layout_rules_and_unrelated_cells() {
    let sheet_xml = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<dimension ref="A1:D2"/>"#,
        r#"<sheetViews><sheetView workbookViewId="0">"#,
        r#"<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>"#,
        r#"</sheetView></sheetViews>"#,
        r#"<cols><col min="1" max="1" width="20" customWidth="1"/></cols>"#,
        r#"<sheetData><row r="1" ht="30" customHeight="1"><c r="A1" s="1"><v>1</v></c></row>"#,
        r#"<row r="2" ht="22" customHeight="1"><c r="A2" s="2"><v>10</v></c>"#,
        r#"<c r="D2" s="3"><v>20</v></c></row></sheetData>"#,
        r#"<dataValidations count="1"><dataValidation type="list" allowBlank="1" sqref="E2">"#,
        r#"<formula1>"Yes,No"</formula1></dataValidation></dataValidations></worksheet>"#
    );
    let defined = concat!(
        r#"<definedNames><definedName name="_xlnm.Print_Area" localSheetId="0">"#,
        r#"Budget!$A$1:$D$10</definedName></definedNames>"#
    );
    let bytes = package(&["Budget"], &[sheet_xml], None, defined, AUTO_CALC, &[]);
    let original_workbook = part_text(&bytes, "xl/workbook.xml");
    let layout_checks = |xml: &str, label: &str| {
        assert!(
            xml.contains(r#"<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>"#),
            "{label}: frozen pane changed: {xml}"
        );
        assert!(
            xml.contains(r#"<col min="1" max="1" width="20" customWidth="1"/>"#),
            "{label}: column width changed: {xml}"
        );
        assert!(
            xml.contains(r#"<row r="2" ht="22" customHeight="1">"#),
            "{label}: row height changed: {xml}"
        );
        assert!(
            xml.contains(r#"<dimension ref="A1:D2"/>"#),
            "{label}: dimension changed unnecessarily: {xml}"
        );
        assert!(
            xml.contains(r#"<dataValidation type="list" allowBlank="1" sqref="E2"><formula1>"Yes,No"</formula1></dataValidation>"#),
            "{label}: validation changed: {xml}"
        );
    };

    let inserted = import(&bytes);
    assert_eq!(inserted.worksheets[0].frozen_rows, Some(1));
    assert_eq!(
        inserted.worksheets[0].row_heights.as_ref().and_then(|heights| heights.get(&1)),
        Some(&22)
    );
    assert!(inserted.worksheets[0]
        .validations
        .as_ref()
        .is_some_and(|rules| rules.contains_key("1,4")));
    let expected_areas = vec!["A1:D10".to_string()];
    assert_eq!(
        inserted.worksheets[0].print_areas.as_deref(),
        Some(expected_areas.as_slice())
    );

    let mut edited = import(&bytes);
    set_number(&mut edited, 0, "1,1", 15.0);
    let saved = crate::storage::produce_xlsx(&edited).expect("insert B2");
    let sheet1 = part_text(&saved.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        sheet1.contains(
            r#"<c r="A2" s="2"><v>10</v></c><c r="B2"><v>15</v></c><c r="D2" s="3"><v>20</v></c>"#
        ),
        "B2 inserted between A2 and D2: {sheet1}"
    );
    layout_checks(&sheet1, "insert");
    assert_eq!(part_text(&saved.bytes, "xl/workbook.xml"), original_workbook);

    let mut reopened = import(&saved.bytes);
    assert_eq!(reopened.worksheets[0].frozen_rows, Some(1));
    assert!(reopened.worksheets[0]
        .validations
        .as_ref()
        .is_some_and(|rules| rules.contains_key("1,4")));
    reopened.worksheets[0]
        .data
        .insert("1,1".to_string(), CellData::default());
    let cleared = crate::storage::produce_xlsx(&reopened).expect("clear B2");
    let cleared_sheet = part_text(&cleared.bytes, "xl/worksheets/sheet1.xml");
    assert!(
        cleared_sheet.contains(
            r#"<c r="A2" s="2"><v>10</v></c><c r="B2"/><c r="D2" s="3"><v>20</v></c>"#
        ),
        "cleared B2 keeps coordinate and siblings: {cleared_sheet}"
    );
    assert!(!cleared_sheet.contains("<v>15</v>"), "cleared value is gone");
    layout_checks(&cleared_sheet, "clear");
    assert_eq!(part_text(&cleared.bytes, "xl/workbook.xml"), original_workbook);

    let reopened = import(&cleared.bytes);
    assert_eq!(number_at(&reopened, 0, "1,0"), 10.0);
    assert_eq!(number_at(&reopened, 0, "1,3"), 20.0);
    assert!(reopened.worksheets[0]
        .data
        .get("1,1")
        .map_or(true, |cell| cell.value.as_deref().unwrap_or("").is_empty()));
    assert_eq!(reopened.worksheets[0].frozen_rows, Some(1));
    assert_eq!(
        reopened.worksheets[0].row_heights.as_ref().and_then(|heights| heights.get(&1)),
        Some(&22)
    );
    assert_eq!(
        reopened.worksheets[0].print_areas.as_deref(),
        Some(expected_areas.as_slice())
    );
}
