//! Prefixed-worksheet reconciliation, insertion and shared-string regressions (#4249).

use super::xlsx_prefixed_fixture::{
    alt_style, default_style, entries_text, fin204_entries, q, x_style, MERGE_REFS,
};
use super::xlsx_prefixed_tests::{cell_fragment, fin204_cell, fin204_model, parts, zip_entries};
use crate::types::CellData;
use botsheet_core::engine::value::CellValue;
use botsheet_core::recalc::recalculate_workbook;
use std::collections::HashSet;

fn number_cell(value: f64) -> CellData {
    CellData {
        value: None,
        typed: Some(CellValue::Number(value)),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn text_cell(text: &str) -> CellData {
    CellData {
        value: None,
        typed: Some(CellValue::Text(text.to_string())),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn part_text(parts: &[(String, Vec<u8>)], name: &str) -> String {
    let data = parts
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, data)| data.as_slice())
        .unwrap_or_else(|| panic!("missing part {name}"));
    String::from_utf8_lossy(data).to_string()
}

fn assert_part_identical(
    before: &[(String, Vec<u8>)],
    after: &[(String, Vec<u8>)],
    name: &str,
) {
    let left = before
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, data)| data.as_slice())
        .unwrap_or_else(|| panic!("missing part {name}"));
    let right = after
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, data)| data.as_slice())
        .unwrap_or_else(|| panic!("missing part {name}"));
    assert_eq!(left, right, "part {name} must stay byte-identical");
}

#[test]
fn fin204_edit_e7_recalculates_and_preserves_style_formulas_merges_and_rows() {
    let style = x_style();
    let entries = fin204_entries(&style);
    let original = zip_entries(&entries);
    let mut model = fin204_model(&original);
    let mut edited = fin204_cell(7, 4);
    edited.typed = Some(CellValue::Number(18.0));
    edited.value = Some("18".to_string());
    model.worksheets[0].data.insert("6,4".to_string(), edited);
    recalculate_workbook(&mut model.worksheets);

    let worksheet = &model.worksheets[0];
    let typed = |key: &str| worksheet.data.get(key).and_then(|cell| cell.typed.clone());
    let value = |key: &str| worksheet.data.get(key).and_then(|cell| cell.value.clone());
    assert_eq!(typed("6,3"), Some(CellValue::Number(24.0)));
    assert_eq!(typed("6,4"), Some(CellValue::Number(18.0)));
    assert_eq!(typed("6,5"), Some(CellValue::Number(6.0)));
    assert_eq!(value("6,5"), Some("6".to_string()));
    assert_eq!(typed("6,6"), Some(CellValue::Number(0.75)));
    assert_eq!(value("6,6"), Some("0.75".to_string()));

    let merged =
        super::xlsx_passthrough::merge_into_original_report(&original, &model).expect("merge");
    let produced = super::xlsx_source::produce_xlsx(&model).expect("export route");
    assert_eq!(produced.plan, super::xlsx_source::XlsxPlan::Preserve);
    assert_eq!(parts(&produced.bytes), parts(&merged.bytes));

    let before = parts(&original);
    let after = parts(&merged.bytes);
    assert_eq!(
        before.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
        after.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
        "save must not add or remove parts"
    );
    assert!(!after.iter().any(|(name, _)| name.contains("sheet2")));
    for name in [
        "[Content_Types].xml",
        "xl/workbook.xml",
        "xl/_rels/workbook.xml.rels",
        "xl/styles.xml",
        "xl/sharedStrings.xml",
    ] {
        assert_part_identical(&before, &after, name);
    }

    let before_sheet = entries_text(&entries, "xl/worksheets/sheet1.xml");
    let after_sheet = part_text(&after, "xl/worksheets/sheet1.xml");
    assert_eq!(
        cell_fragment(&before_sheet, "D7"),
        cell_fragment(&after_sheet, "D7"),
        "D7 must stay verbatim"
    );
    let e7 = cell_fragment(&after_sheet, "E7");
    assert!(e7.starts_with("<x:c"), "E7 prefix lost: {e7}");
    assert!(e7.contains("s=\"21\""), "E7 style 21 lost: {e7}");
    assert!(e7.contains("<x:v>18</x:v>"), "E7 value not patched: {e7}");
    let f7 = cell_fragment(&after_sheet, "F7");
    assert!(f7.contains("<x:f>D7-E7</x:f>"), "F7 formula lost: {f7}");
    assert!(f7.contains("<x:v>6</x:v>"), "F7 cache not refreshed: {f7}");
    let g7 = cell_fragment(&after_sheet, "G7");
    assert!(
        g7.contains("<x:f>IFERROR(E7/D7,0)</x:f>"),
        "G7 formula lost: {g7}"
    );
    assert!(
        g7.contains("<x:v>0.75</x:v>"),
        "G7 cache not refreshed: {g7}"
    );
    assert!(after_sheet.contains("<x:cfRule"), "conditional format lost");
    assert_eq!(after_sheet.matches("<x:mergeCell ").count(), 6);
    for reference in MERGE_REFS {
        assert!(
            after_sheet.contains(&format!("<x:mergeCell ref=\"{reference}\"/>")),
            "merge {reference} lost"
        );
    }

    let scan_before = super::xlsx_cell_scan::scan_sheet(&before_sheet).expect("scan source");
    let scan_after = super::xlsx_cell_scan::scan_sheet(&after_sheet).expect("scan merged");
    assert_eq!(scan_after.cells.len(), 120);
    assert_eq!(scan_after.rows.len(), 15);
    for (row, source_row) in &scan_before.rows {
        if *row == 6 {
            continue;
        }
        let output_row = scan_after.rows.get(row).expect("row");
        assert_eq!(
            &before_sheet[source_row.start..source_row.close_end],
            &after_sheet[output_row.start..output_row.close_end],
            "untouched row {} must stay verbatim",
            row + 1
        );
    }

    let second = super::xlsx_passthrough::merge_into_original_report(&merged.bytes, &model)
        .expect("second save");
    assert_eq!(parts(&merged.bytes), parts(&second.bytes));
}

#[test]
fn forced_patch_inserts_absent_cell_and_new_final_row_and_second_save_stays_valid() {
    for style in [default_style(), x_style(), alt_style()] {
        let entries = fin204_entries(&style);
        let original = zip_entries(&entries);
        let mut model = fin204_model(&original);
        let worksheet = &mut model.worksheets[0];
        worksheet
            .data
            .insert("6,8".to_string(), number_cell(99.0));
        worksheet
            .data
            .insert("15,0".to_string(), text_cell("Grand total"));
        worksheet
            .data
            .insert("15,1".to_string(), number_cell(24.0));

        let before_sheet = entries_text(&entries, "xl/worksheets/sheet1.xml");
        let scan_before = super::xlsx_cell_scan::scan_sheet(&before_sheet).expect("scan source");
        assert_eq!(scan_before.cells.len(), 120);
        assert!(!scan_before.cells.iter().any(|cell| cell.reference == "I7"));
        assert!(!scan_before.cells.iter().any(|cell| cell.reference == "A16"));

        let merged =
            super::xlsx_passthrough::merge_into_original_report(&original, &model).expect("merge");
        assert_eq!(merged.report.cells_preserved, 120);
        assert_eq!(merged.report.cells_reemitted, 3);

        let before = parts(&original);
        let after = parts(&merged.bytes);
        assert_eq!(
            before.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
            after.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
            "style {:?}: insertions must not add parts",
            style.main
        );
        assert!(!after.iter().any(|(name, _)| name.contains("sheet2")));
        for name in [
            "[Content_Types].xml",
            "xl/workbook.xml",
            "xl/_rels/workbook.xml.rels",
            "xl/styles.xml",
        ] {
            assert_part_identical(&before, &after, name);
        }

        let after_sheet = part_text(&after, "xl/worksheets/sheet1.xml");
        let scan_after = super::xlsx_cell_scan::scan_sheet(&after_sheet).expect("scan merged");
        assert_eq!(scan_after.cells.len(), 123);
        assert_eq!(scan_after.rows.len(), 16);
        let refs: HashSet<&str> = scan_after
            .cells
            .iter()
            .map(|cell| cell.reference.as_str())
            .collect();
        assert_eq!(refs.len(), 123, "duplicate coordinate after insertions");
        assert!(refs.contains("I7") && refs.contains("A16") && refs.contains("B16"));
        assert!(
            scan_after
                .cells
                .iter()
                .all(|cell| cell.prefix == style.main),
            "style {:?}: all cells must keep the worksheet prefix",
            style.main
        );
        let row7: Vec<&str> = scan_after
            .cells
            .iter()
            .filter(|cell| cell.row == 6)
            .map(|cell| cell.reference.as_str())
            .collect();
        assert_eq!(
            row7,
            vec!["A7", "B7", "C7", "D7", "E7", "F7", "G7", "H7", "I7"]
        );
        let row16: Vec<&str> = scan_after
            .cells
            .iter()
            .filter(|cell| cell.row == 15)
            .map(|cell| cell.reference.as_str())
            .collect();
        assert_eq!(row16, vec!["A16", "B16"]);
        let dimension = q(&style.main, "dimension");
        assert!(
            after_sheet.contains(&format!("<{dimension} ref=\"A1:I16\"/>")),
            "dimension not expanded: {after_sheet}"
        );
        let new_row = format!("<{} r=\"16\">", q(&style.main, "row"));
        let new_cell = format!("<{} r=\"I7\">", q(&style.main, "c"));
        let close = format!("</{}>", q(&style.main, "sheetData"));
        assert!(after_sheet.contains(&new_row), "new row missing prefix");
        assert!(after_sheet.contains(&new_cell), "absent cell missing prefix");
        let row_at = after_sheet.find(&new_row).expect("new row position");
        let close_at = after_sheet.find(&close).expect("sheetData close");
        assert!(row_at < close_at, "new row must precede sheetData close");

        let second = super::xlsx_passthrough::merge_into_original_report(&merged.bytes, &model)
            .expect("second save");
        assert_eq!(second.report.cells_reemitted, 0);
        assert_eq!(parts(&merged.bytes), parts(&second.bytes));
        let second_sheet = part_text(&parts(&second.bytes), "xl/worksheets/sheet1.xml");
        let second_scan =
            super::xlsx_cell_scan::scan_sheet(&second_sheet).expect("scan second save");
        assert_eq!(second_scan.cells.len(), 123);
        assert_eq!(
            second_scan
                .cells
                .iter()
                .map(|cell| cell.reference.as_str())
                .collect::<HashSet<_>>()
                .len(),
            123
        );
    }
}

#[test]
fn prefixed_shared_strings_append_with_table_prefix_and_preserve_existing_entries() {
    for style in [default_style(), x_style(), alt_style()] {
        let entries = fin204_entries(&style);
        let original = zip_entries(&entries);
        let mut model = fin204_model(&original);
        let mut edited = model.worksheets[0]
            .data
            .get("6,7")
            .cloned()
            .expect("H7");
        edited.typed = Some(CellValue::Text("Reviewed".to_string()));
        edited.value = None;
        model.worksheets[0].data.insert("6,7".to_string(), edited);

        let merged =
            super::xlsx_passthrough::merge_into_original_report(&original, &model).expect("merge");
        let before = parts(&original);
        let after = parts(&merged.bytes);
        let before_shared = entries_text(&entries, "xl/sharedStrings.xml");
        let after_shared = part_text(&after, "xl/sharedStrings.xml");
        let si = q(&style.main, "si");
        let t = q(&style.main, "t");
        let sst = q(&style.main, "sst");
        let appended = format!("<{si}><{t} xml:space=\"preserve\">Reviewed</{t}></{si}>");
        let expected = before_shared
            .replace("uniqueCount=\"36\"", "uniqueCount=\"37\"")
            .replace(&format!("</{sst}>"), &format!("{appended}</{sst}>"));
        assert_eq!(after_shared, expected, "style {:?}", style.main);
        assert!(
            after_shared.contains("count=\"36\""),
            "count must stay the 36 shared-string cell references: {after_shared}"
        );

        let after_sheet = part_text(&after, "xl/worksheets/sheet1.xml");
        let h7 = cell_fragment(&after_sheet, "H7");
        let v = q(&style.main, "v");
        assert!(
            h7.contains(&format!("<{v}>36</{v}>")),
            "style {:?}: H7 not patched to appended string: {h7}",
            style.main
        );
        assert!(h7.contains("t=\"s\""), "style {:?}: H7 type lost: {h7}", style.main);
        for name in [
            "[Content_Types].xml",
            "xl/workbook.xml",
            "xl/_rels/workbook.xml.rels",
            "xl/styles.xml",
        ] {
            assert_part_identical(&before, &after, name);
        }
    }
}
