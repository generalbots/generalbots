//! Dirty-cell passthrough tests (#3265).
//!
//! The fixture is a hand-built OOXML package whose cells carry what the old
//! patcher used to drop: cell metadata (`cm`, `vm`, `ph`), an inline rich-text
//! string with runs and a shared formula with a cached value. A save that edits
//! nothing must return those bytes untouched; a save that edits one cell must
//! rewrite only that cell.

use crate::types::{CellData, Spreadsheet};
use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{CellStyle, PassthroughWarningCode};
use std::io::{Cursor, Read, Write};

fn zip_with_entries(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        for (name, data) in entries {
            writer.start_file(*name, options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

fn parts(bytes: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut out = Vec::new();
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().map(|name| name.to_string()).unwrap_or_default();
        let mut content = Vec::new();
        file.read_to_end(&mut content).expect("read");
        out.push((name, content));
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn entry<'a>(parts: &'a [(String, Vec<u8>)], name: &str) -> &'a [u8] {
    parts
        .iter()
        .find(|(part, _)| part == name)
        .map(|(_, data)| data.as_slice())
        .unwrap_or_else(|| panic!("missing part {name}"))
}

fn text_of(parts: &[(String, Vec<u8>)], name: &str) -> String {
    String::from_utf8_lossy(entry(parts, name)).to_string()
}

const WORKBOOK: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
    r#"<sheets><sheet name="Report" sheetId="1" r:id="rId1"/></sheets></workbook>"#
);

const WORKBOOK_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
    r#"</Relationships>"#
);

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet1.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"</Types>"#
);

/// A1 is inline rich text with two runs, B1 a plain number carrying cell
/// metadata, C1 a shared formula with a cached value.
const SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheetData>"#,
    r#"<row r="1">"#,
    r#"<c r="A1" s="1" cm="1" vm="2" t="inlineStr"><is>"#,
    r#"<r><rPr><b/></rPr><t>Rich</t></r><r><t xml:space="preserve"> text</t></r>"#,
    r#"</is></c>"#,
    r#"<c r="B1" s="2" cm="3" vm="4" ph="1"><v>7</v></c>"#,
    r#"<c r="C1" s="3"><f t="shared" si="0" ref="C1:C2">A1&amp;"!"</f><v>Rich text!</v></c>"#,
    r#"</row>"#,
    r#"<row r="2"><c r="C2"><f t="shared" si="0"/><v>ok</v></c></row>"#,
    r#"</sheetData></worksheet>"#
);

const SHARED: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="2">"#,
    r#"<si><t>Item</t></si><si><t>Total</t></si></sst>"#
);

fn attributed_package() -> Vec<u8> {
    zip_with_entries(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", br#"<Relationships/>"#),
        ("xl/workbook.xml", WORKBOOK.as_bytes()),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.as_bytes()),
        ("xl/worksheets/sheet1.xml", SHEET.as_bytes()),
        (
            "xl/worksheets/_rels/sheet1.xml.rels",
            br#"<Relationships/>"#,
        ),
        ("xl/sharedStrings.xml", SHARED.as_bytes()),
        ("xl/styles.xml", br#"<styleSheet/>"#),
        ("xl/drawings/drawing1.xml", br#"<xdr:wsDr/>"#),
        ("xl/charts/chart1.xml", br#"<c:chartSpace/>"#),
        (
            "xl/pivotTables/pivotTable1.xml",
            br#"<pivotTableDefinition/>"#,
        ),
    ])
}

fn cell(typed: CellValue) -> CellData {
    CellData {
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

/// The model an import leaves for `SHEET`: it knows the flattened rich text, the
/// number and the formula body — not the runs, the metadata or the shared si.
fn attributed_model(original: &[u8]) -> Spreadsheet {
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.source_bytes = Some(original.to_vec());
    model.source_path = Some("drive/report.xlsx".to_string());
    model.source_bucket = Some("gbo".to_string());
    let worksheet = &mut model.worksheets[0];
    worksheet.name = "Report".to_string();
    worksheet.data.insert(
        "0,0".to_string(),
        cell(CellValue::Text("Rich text".to_string())),
    );
    worksheet
        .data
        .insert("0,1".to_string(), cell(CellValue::Number(7.0)));
    let mut formula = cell(CellValue::Text("Rich text!".to_string()));
    formula.formula = Some("=A1&\"!\"".to_string());
    worksheet.data.insert("0,2".to_string(), formula);
    model
}

/// #3265 — a save that edits nothing keeps every part, worksheet included,
/// byte-identical: the inline rich text, `cm`/`vm`/`ph` and the shared formula
/// cached value survive verbatim.
#[test]
fn untouched_save_is_byte_identical_including_the_worksheet() {
    let original = attributed_package();
    let model = attributed_model(&original);
    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &model)
        .expect("merge");

    let before = parts(&original);
    let after = parts(&merged.bytes);
    assert_eq!(before.len(), after.len(), "part list must not change");
    for ((name, source), (merged_name, merged_data)) in before.iter().zip(after.iter()) {
        assert_eq!(name, merged_name);
        assert_eq!(source, merged_data, "part {name} must stay byte-identical");
    }

    let report = merged.report;
    assert_eq!(
        report.cells_preserved, 3,
        "all three model cells are verbatim"
    );
    assert_eq!(report.cells_reemitted, 0, "no cell is re-emitted");
    assert!(!report.is_degraded(), "a faithful save reports no warning");
    assert!(
        report.summary().contains("preserved=3"),
        "{}",
        report.summary()
    );
    assert!(
        report.summary().contains("re-emitted=0"),
        "{}",
        report.summary()
    );
}

/// #3265 — editing one cell rewrites only that cell; the surrounding rich-text
/// and metadata cells keep their exact bytes.
#[test]
fn single_cell_edit_rewrites_only_that_cell() {
    let original = attributed_package();
    let mut model = attributed_model(&original);
    model.worksheets[0]
        .data
        .insert("0,1".to_string(), cell(CellValue::Number(42.0)));

    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &model)
        .expect("merge");
    let before = text_of(&parts(&original), "xl/worksheets/sheet1.xml");
    let after = text_of(&parts(&merged.bytes), "xl/worksheets/sheet1.xml");
    let expected = before.replace(
        r#"<c r="B1" s="2" cm="3" vm="4" ph="1"><v>7</v></c>"#,
        r#"<c r="B1" s="2" cm="3" vm="4" ph="1"><v>42</v></c>"#,
    );
    assert_eq!(after, expected, "only the edited cell may change");
    assert_eq!(merged.report.cells_preserved, 2);
    assert_eq!(merged.report.cells_reemitted, 1);
}

/// #3265 — a style-only change on the model does not rewrite the cell (the
/// passthrough keeps the source style index), so the value and metadata stay.
#[test]
fn style_only_change_does_not_rewrite_the_value() {
    let original = attributed_package();
    let mut model = attributed_model(&original);
    let mut styled = model.worksheets[0].data["0,0"].clone();
    styled.style = Some(CellStyle {
        font_weight: Some("bold".to_string()),
        ..CellStyle::default()
    });
    model.worksheets[0].data.insert("0,0".to_string(), styled);

    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &model)
        .expect("merge");
    let before = text_of(&parts(&original), "xl/worksheets/sheet1.xml");
    let after = text_of(&parts(&merged.bytes), "xl/worksheets/sheet1.xml");
    assert_eq!(after, before, "a style-only change must not touch the XML");
    assert!(after.contains("<v>7</v>"), "the value survives");
    assert_eq!(merged.report.cells_reemitted, 0);
}

/// #3265 acceptance 3 — an edited inline rich-text cell cannot keep its runs;
/// the save succeeds and the report names the degradation with a type.
#[test]
fn edited_rich_text_reports_the_flattened_runs() {
    let original = attributed_package();
    let mut model = attributed_model(&original);
    model.worksheets[0].data.insert(
        "0,0".to_string(),
        cell(CellValue::Text("Rich!".to_string())),
    );

    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &model)
        .expect("the save must still succeed");
    let after = text_of(&parts(&merged.bytes), "xl/worksheets/sheet1.xml");
    assert!(
        after.contains(r#"<c r="A1" s="1" cm="1" vm="2" t="inlineStr">"#),
        "metadata survives the rebuild and inline strings stay inline: {after}"
    );
    assert!(
        after.contains("Rich!"),
        "the edited inline cell carries its flattened text: {after}"
    );
    assert!(
        !after.contains("<rPr>"),
        "the edited cell carries the flattened text, not runs"
    );
    let shared = text_of(&parts(&merged.bytes), "xl/sharedStrings.xml");
    assert!(
        !shared.contains("Rich!"),
        "an inline string must not be converted into a shared-string entry"
    );
    assert!(merged.report.is_degraded());
    assert_eq!(
        merged.report.warnings[0].code,
        PassthroughWarningCode::RichTextFlattened
    );
    assert_eq!(merged.report.warnings[0].reference, "A1");
    assert_eq!(merged.report.warning_codes(), "rich_text_flattened");
}

/// #3265 acceptance 3 — replacing a shared formula cannot keep its `si`/`ref`;
/// the save succeeds and the structure loss is typed.
#[test]
fn changed_shared_formula_reports_the_lost_structure() {
    let original = attributed_package();
    let mut model = attributed_model(&original);
    let formula_cell = model.worksheets[0]
        .data
        .get_mut("0,2")
        .expect("formula cell");
    formula_cell.formula = Some("=A1&\"?\"".to_string());

    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&original, &model)
        .expect("the save must still succeed");
    let after = text_of(&parts(&merged.bytes), "xl/worksheets/sheet1.xml");
    assert!(
        after.contains(r#"<c r="C1" s="3"><f>A1&amp;&quot;?&quot;</f></c>"#),
        "the edited formula keeps its style: {after}"
    );
    assert!(
        merged.report.warnings.iter().any(|warning| warning.code
            == PassthroughWarningCode::FormulaStructureLost
            && warning.reference == "C1"),
        "{:?}",
        merged.report.warnings
    );
}

/// #3265 acceptance 3 — a worksheet part the package references but lacks is
/// named with a typed warning instead of being rewritten; the save succeeds.
#[test]
fn missing_worksheet_part_is_reported_not_fatal() {
    let rels = WORKBOOK_RELS.replace("worksheets/sheet1.xml", "worksheets/sheet9.xml");
    let package = zip_with_entries(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", br#"<Relationships/>"#),
        ("xl/workbook.xml", WORKBOOK.as_bytes()),
        ("xl/_rels/workbook.xml.rels", rels.as_bytes()),
        ("xl/styles.xml", br#"<styleSheet/>"#),
    ]);
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.source_bytes = Some(package.clone());
    model.worksheets[0].name = "Report".to_string();
    model.worksheets[0]
        .data
        .insert("0,0".to_string(), cell(CellValue::Number(1.0)));

    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&package, &model)
        .expect("the save must still succeed");
    assert!(merged.report.is_degraded());
    let warning = &merged.report.warnings[0];
    assert_eq!(warning.code, PassthroughWarningCode::WorksheetNotPatched);
    assert!(warning.part.contains("sheet9.xml"), "{}", warning.part);
    assert_eq!(merged.report.cells_reemitted, 0);
}

/// #3265 — imported layout (widths, heights, merges, frozen pane) must not be
/// re-serialized on a save that changes nothing: the worksheet stays identical.
#[test]
fn untouched_layout_is_not_rewritten() {
    let layout_sheet = concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetViews><sheetView workbookViewId="0">"#,
        r#"<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>"#,
        r#"</sheetView></sheetViews>"#,
        r#"<cols><col min="1" max="1" width="30" customWidth="1"/></cols>"#,
        r#"<sheetData><row r="1" ht="25" customHeight="1"><c r="A1"><v>1</v></c></row></sheetData>"#,
        r#"<mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells>"#,
        r#"</worksheet>"#
    );
    let package = zip_with_entries(&[
        ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
        ("_rels/.rels", br#"<Relationships/>"#),
        ("xl/workbook.xml", WORKBOOK.as_bytes()),
        ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.as_bytes()),
        ("xl/worksheets/sheet1.xml", layout_sheet.as_bytes()),
        ("xl/styles.xml", br#"<styleSheet/>"#),
    ]);
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.source_bytes = Some(package.clone());
    let worksheet = &mut model.worksheets[0];
    worksheet.name = "Report".to_string();
    worksheet
        .data
        .insert("0,0".to_string(), cell(CellValue::Number(1.0)));
    worksheet.column_widths = Some(std::collections::HashMap::from([(0u32, 30u32)]));
    worksheet.row_heights = Some(std::collections::HashMap::from([(0u32, 25u32)]));
    worksheet.frozen_rows = Some(1);
    worksheet.merged_cells = Some(vec![crate::types::MergedCell {
        start_row: 0,
        start_col: 0,
        end_row: 0,
        end_col: 1,
    }]);

    let merged = crate::storage::xlsx_passthrough::merge_into_original_report(&package, &model)
        .expect("merge");
    assert_eq!(
        text_of(&parts(&merged.bytes), "xl/worksheets/sheet1.xml"),
        layout_sheet,
        "layout and cells must stay byte-identical"
    );
    assert_eq!(merged.report.cells_preserved, 1);
    assert_eq!(merged.report.cells_reemitted, 0);
}
