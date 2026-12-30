//! FIN-204 / #4245 dirty-cell matching for `t="str"` string cells.
//!
//! `t="str"` carries its decoded text in `<v>` (formula string cells cache the
//! same way). Matching it against the model's desired text keeps an untouched
//! workbook byte-identical instead of re-emitting those cells, while a formula
//! cell whose cached value differs must still be treated as changed.

use super::xlsx_cell_build::Desired;
use super::xlsx_cell_match::{matches_source, source_parts};
use super::xlsx_shared_strings::SharedStrings;

const EMPTY_SHARED: &str = r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"/>"#;

fn text_desired(text: &str) -> Desired {
    Desired::Text(text.to_string())
}

#[test]
fn formula_string_cell_matches_only_its_cached_text() {
    let shared = SharedStrings::from_xml(Some(EMPTY_SHARED));
    let plain = r#"<c r="B2" s="5" t="str"><v>Fee review</v></c>"#;
    let parts = source_parts(plain).expect("source parts");
    assert!(matches_source(
        &parts,
        None,
        &text_desired("Fee review"),
        &shared
    ));
    assert!(!matches_source(
        &parts,
        None,
        &text_desired("Other text"),
        &shared
    ));

    let formula = r#"<c r="C2" t="str"><f>A1&amp;"!"</f><v>Rich text!</v></c>"#;
    let parts = source_parts(formula).expect("formula source parts");
    assert!(matches_source(
        &parts,
        None,
        &text_desired("Rich text!"),
        &shared
    ));
    assert!(
        !matches_source(&parts, None, &text_desired("Stale cache"), &shared),
        "a formula cell with a mismatched cached value must not match"
    );
}

#[test]
fn prefixed_formula_string_cell_decodes_xml_entities() {
    let shared = SharedStrings::from_xml(Some(EMPTY_SHARED));
    let raw = r#"<x:c r="B3" s="6" t="str"><x:v>Bruma &amp; Sons &#8212; FIN-204</x:v></x:c>"#;
    let parts = source_parts(raw).expect("prefixed source parts");
    assert!(matches_source(
        &parts,
        None,
        &text_desired("Bruma & Sons \u{2014} FIN-204"),
        &shared
    ));
    assert!(!matches_source(
        &parts,
        None,
        &text_desired("Bruma & Sons"),
        &shared
    ));
}

fn zip_with_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(data).expect("write entry");
        }
        writer.finish().expect("finish zip");
    }
    buffer.into_inner()
}

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("zip entry");
        let name = file.name().map(|name| name.to_string()).unwrap_or_default();
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read entry");
        out.push((name, content));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn text_cell(typed: botsheet_core::engine::value::CellValue) -> crate::types::CellData {
    crate::types::CellData {
        value: None,
        typed: Some(typed),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

/// A FIN-204-shaped prefixed worksheet: plain `t="str"` cells plus a formula
/// string cell all carry their text in `<v>`.
const FIN204_STYLE_SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<x:worksheet xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><x:sheetData>"#,
    r#"<x:row r="1"><x:c r="A1" s="3" t="str"><x:v>Fee review</x:v></x:c>"#,
    r#"<x:c r="B1" s="3" t="str"><x:v>As of 9 am</x:v></x:c>"#,
    r#"<x:c r="C1" s="3" t="str"><x:v>Daily review</x:v></x:c></x:row>"#,
    r#"<x:row r="2"><x:c r="A2" s="5" t="str"><x:v>Workstream</x:v></x:c>"#,
    r#"<x:c r="B2" s="5" t="str"><x:v>Owner</x:v></x:c>"#,
    r#"<x:c r="C2" s="5" t="str"><x:v>Planned</x:v></x:c></x:row>"#,
    r#"<x:row r="3"><x:c r="A3" s="6"><x:f>SUM(B1:B2)</x:f><x:v>3</x:v></x:c>"#,
    r#"<x:c r="B3" s="6" t="str"><x:f>A1&amp;"!"</x:f><x:v>Fee review!</x:v></x:c></x:row>"#,
    r#"</x:sheetData></x:worksheet>"#
);

fn fin204_style_package() -> Vec<u8> {
    let workbook = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<x:workbook xmlns:x="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<x:sheets><x:sheet name="Daily review" sheetId="1" r:id="rId1"/></x:sheets></x:workbook>"#
    );
    let rels = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
        r#"</Relationships>"#
    );
    let content_types = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/xl/worksheets/sheet1.xml" "#,
        r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"</Types>"#
    );
    zip_with_entries(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", br#"<Relationships/>"#),
        ("xl/workbook.xml", workbook.as_bytes()),
        ("xl/_rels/workbook.xml.rels", rels.as_bytes()),
        ("xl/worksheets/sheet1.xml", FIN204_STYLE_SHEET.as_bytes()),
        ("xl/worksheets/_rels/sheet1.xml.rels", br#"<Relationships/>"#),
        ("xl/styles.xml", br#"<styleSheet/>"#),
    ])
}

#[test]
fn fin204_style_noop_save_preserves_every_part_and_reports_no_reemission() {
    use botsheet_core::engine::value::CellValue;

    let original = fin204_style_package();
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.source_bytes = Some(original.clone());
    model.source_path = Some("drive/fin204.xlsx".to_string());
    let worksheet = &mut model.worksheets[0];
    worksheet.name = "Daily review".to_string();
    for (key, value) in [
        ("0,0", "Fee review"),
        ("0,1", "As of 9 am"),
        ("0,2", "Daily review"),
        ("1,0", "Workstream"),
        ("1,1", "Owner"),
        ("1,2", "Planned"),
        ("2,1", "Fee review!"),
    ] {
        worksheet.data.insert(
            key.to_string(),
            text_cell(CellValue::Text(value.to_string())),
        );
    }
    let mut formula = text_cell(CellValue::Number(3.0));
    formula.formula = Some("=SUM(B1:B2)".to_string());
    worksheet.data.insert("2,0".to_string(), formula);

    let merged =
        crate::storage::xlsx_passthrough::merge_into_original_report(&original, &model)
            .expect("merge");
    let before = parts(&original);
    let after = parts(&merged.bytes);
    assert_eq!(
        before.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
        after.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
        "a no-op save must not add or remove parts"
    );
    for ((name, source), (merged_name, merged_data)) in before.iter().zip(after.iter()) {
        assert_eq!(name, merged_name);
        assert_eq!(source, merged_data, "part {name} must stay byte-identical");
    }
    assert_eq!(merged.bytes.len(), original.len(), "the package size must not drift");
    assert_eq!(merged.report.cells_preserved, 8);
    assert_eq!(merged.report.cells_reemitted, 0);
    assert!(!merged.report.is_degraded());
    assert!(merged.report.summary().contains("preserved=8"));
    assert!(merged.report.summary().contains("re-emitted=0"));
}
