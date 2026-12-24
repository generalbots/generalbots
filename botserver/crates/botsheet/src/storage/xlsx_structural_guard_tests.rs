//! Structural patch guards and numeric/text fidelity tests (#4686, #4687,
//! #4688, #4689, #4692).

use crate::types::CellData;
use botsheet_core::engine::value::CellValue;
use std::io::{Cursor, Read, Write};

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    r#"<Override PartName="/xl/sharedStrings.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#,
    r#"</Types>"#
);

const WORKBOOK: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<sheets><sheet name="Sheet1" sheetId="1" r:id="rId1"/></sheets></workbook>"#
);

const WORKBOOK_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
    r#"</Relationships>"#
);

const SHARED: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1">"#,
    r#"<si><t>Mês</t></si></sst>"#
);

const SHARED_PHONETIC: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1">"#,
    r#"<si><t>東京</t><rPh sb="0" eb="1"><t>トウキョウ</t></rPh><phoneticPr fontId="1"/></si></sst>"#
);

fn package(sheet: &str, shared: &str) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let entries: [(&str, &[u8]); 7] = [
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", br#"<Relationships/>"#),
            ("xl/workbook.xml", WORKBOOK.as_bytes()),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes()),
            ("xl/styles.xml", br#"<styleSheet/>"#),
            ("xl/sharedStrings.xml", shared.as_bytes()),
        ];
        for (name, data) in entries {
            writer.start_file(name, options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

fn part(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut file = archive.by_name(name).expect("part");
    let mut content = Vec::new();
    file.read_to_end(&mut content).expect("read");
    content
}

fn model(original: &[u8], key: &str, cell: CellData) -> crate::types::Spreadsheet {
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.source_bytes = Some(original.to_vec());
    sheet.source_path = Some("drive/guard.xlsx".to_string());
    sheet.source_bucket = Some("gbo".to_string());
    sheet.worksheets[0].name = "Sheet1".to_string();
    sheet.worksheets[0].data.insert(key.to_string(), cell);
    sheet
}

fn number(value: f64) -> CellData {
    let mut cell = CellData::default();
    cell.typed = Some(CellValue::Number(value));
    cell.value = Some(value.to_string());
    cell
}

fn text(value: &str) -> CellData {
    let mut cell = CellData::default();
    cell.typed = Some(CellValue::Text(value.to_string()));
    cell.value = Some(value.to_string());
    cell
}

#[test]
fn numeric_single_patch_changes_only_target_and_keeps_scientific_sibling() {
    let sheet_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1.2E-5</v></c></row>"#,
        r#"<row r="2"><c r="B2" s="4"><v>7</v></c><c r="C2"><v>1.2E-5</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(sheet_xml, SHARED);
    let mut sheet = model(&original, "1,1", number(9.0));
    let outcome =
        crate::storage::xlsx_passthrough::merge_into_original_report(&original, &sheet).expect("merge");
    let after = String::from_utf8_lossy(&part(&outcome.bytes, "xl/worksheets/sheet1.xml")).to_string();
    assert!(after.contains(r#"<c r="B2" s="4"><v>9</v></c>"#), "{after}");
    assert!(after.contains(r#"<c r="C2"><v>1.2E-5</v></c>"#), "sibling bytes changed: {after}");
    assert!(after.contains(r#"<c r="A1"><v>1.2E-5</v></c>"#), "{after}");

    sheet.worksheets[0].data.clear();
    let mut invalid = number(f64::NAN);
    invalid.value = None;
    sheet.worksheets[0].data.insert("1,1".to_string(), invalid);
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &sheet)
        .expect_err("non-finite refused");
    assert!(error.contains("non-finite number"), "{error}");
}

#[test]
fn leading_zero_identifier_stays_text_instead_of_becoming_numeric() {
    let sheet_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="inlineStr"><is><t>old</t></is></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(sheet_xml, SHARED);
    let mut cell = CellData::default();
    cell.value = Some("0017".to_string());
    let sheet = model(&original, "0,0", cell);
    let outcome =
        crate::storage::xlsx_passthrough::merge_into_original_report(&original, &sheet).expect("merge");
    let after = String::from_utf8_lossy(&part(&outcome.bytes, "xl/worksheets/sheet1.xml")).to_string();
    assert!(after.contains("0017"), "{after}");
    assert!(after.contains(r#"t="inlineStr""#), "{after}");
    assert!(!after.contains("<v>17</v>"), "identifier became numeric: {after}");
}

#[test]
fn merged_follower_and_array_follower_are_refused_while_anchors_remain_editable() {
    let merged_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="B1"><v>2</v></c></row>"#,
        r#"</sheetData><mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells></worksheet>"#
    );
    let original = package(merged_xml, SHARED);
    let follower = model(&original, "0,1", number(5.0));
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &follower)
        .expect_err("merged follower refused");
    assert!(error.contains("non-anchor member of merged range A1:B1"), "{error}");
    let anchor = model(&original, "0,0", number(5.0));
    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &anchor)
        .expect("anchor editable");
    let after = String::from_utf8_lossy(&part(&merged.bytes, "xl/worksheets/sheet1.xml")).to_string();
    assert!(after.contains(r#"<mergeCell ref="A1:B1"/>"#), "{after}");

    let array_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><f t="array" ref="A1:A3">A2+1</f><v>2</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>3</v></c></row>"#,
        r#"<row r="3"><c r="A3"><v>4</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(array_xml, SHARED);
    let array_follower = model(&original, "1,0", number(10.0));
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &array_follower)
        .expect_err("array follower refused");
    assert!(error.contains("follower of array or spill range A1:A3"), "{error}");
    let mut array_anchor = text("changed");
    array_anchor.formula = None;
    let anchor = model(&original, "0,0", array_anchor);
    assert!(crate::storage::xlsx_passthrough::merge_into_original_report(&original, &anchor).is_ok());
}

#[test]
fn duplicate_coordinate_and_duplicate_row_are_refused() {
    let duplicate_cell = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c><c r="A1"><v>2</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(duplicate_cell, SHARED);
    let sheet = model(&original, "0,0", number(9.0));
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &sheet)
        .expect_err("duplicate coordinate refused");
    assert!(error.contains("duplicate cell A1"), "{error}");

    let duplicate_row = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><v>1</v></c></row>"#,
        r#"<row r="1"><c r="B1"><v>2</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(duplicate_row, SHARED);
    let sheet = model(&original, "0,0", number(9.0));
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &sheet)
        .expect_err("duplicate row refused");
    assert!(error.contains("duplicate row 1"), "{error}");
}

#[test]
fn invalid_shared_index_and_phonetic_edit_are_refused() {
    let invalid_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>9</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(invalid_xml, SHARED);
    let sheet = model(&original, "0,0", text("x"));
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &sheet)
        .expect_err("invalid shared index refused");
    assert!(error.contains("outside the table"), "{error}");

    let phonetic_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>0</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(phonetic_xml, SHARED_PHONETIC);
    // Untouched save keeps the phonetic bytes identical.
    let untouched = model(&original, "0,0", text("東京"));
    let kept = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &untouched)
        .expect("untouched phonetic save");
    assert_eq!(
        part(&kept.bytes, "xl/sharedStrings.xml"),
        part(&original, "xl/sharedStrings.xml")
    );
    // Editing the referenced cell refuses instead of flattening the phonetic runs.
    let mut edited = model(&original, "0,0", text("変更"));
    edited.worksheets[0].data.get_mut("0,0").expect("cell").typed =
        Some(CellValue::Text("変更".to_string()));
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &edited)
        .expect_err("phonetic edit refused");
    assert!(error.contains("phonetic markup"), "{error}");
}

#[test]
fn external_reference_reached_from_changed_cell_refuses_preservation() {
    let sheet_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1"><f>'[Book.xlsx]Sheet1'!A1+B1</f><v>3</v></c><c r="B1"><v>1</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let original = package(sheet_xml, SHARED);
    let mut sheet = model(&original, "0,1", number(4.0));
    let mut formula = CellData::default();
    formula.formula = Some("='[Book.xlsx]Sheet1'!A1+B1".to_string());
    formula.typed = Some(CellValue::Number(3.0));
    formula.value = Some("3".to_string());
    sheet.worksheets[0].data.insert("0,0".to_string(), formula);
    let error = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &sheet)
        .expect_err("external dependency refused");
    assert!(error.contains("external workbook"), "{error}");
}
