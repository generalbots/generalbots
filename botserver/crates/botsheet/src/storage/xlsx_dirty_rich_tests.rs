//! Inline rich-text passthrough tests (#3265 follow-up).
//!
//! openpyxl writes `CellRichText` as `t="inlineStr"` with `<r><rPr>…<t>` runs.
//! umya's cell reader keeps only the LAST run's `<t>`, so the imported model text
//! is one run, not the concatenation. The comparator must accept that (the runs
//! are not modelled for inline strings) and preserve the source bytes instead of
//! re-emitting a flattened cell — while a real text edit is refused instead
//! of flattening the runs.

use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{PassthroughReport, PassthroughWarningCode};
use std::io::{Cursor, Read, Write};

const CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Override PartName="/xl/workbook.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet1.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"<Override PartName="/xl/styles.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    r#"</Types>"#
);

const PACKAGE_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
    r#"</Relationships>"#
);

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
    r#"</Relationships>"#
);

/// Exactly the shape openpyxl 3.1 writes for a bold + italic `CellRichText`
/// cell (inline string with runs), a numeric cell and a merged range.
const SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<dimension ref="A1:B2"/>"#,
    r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is>"#,
    r#"<r><rPr><b val="1"/></rPr><t>Bold</t></r>"#,
    r#"<r><rPr><i val="1"/></rPr><t>Italic</t></r>"#,
    r#"</is></c></row>"#,
    r#"<row r="2"><c r="B2" t="n"><v>7</v></c></row></sheetData>"#,
    r#"<mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells>"#,
    r#"</worksheet>"#
);

fn rich_text_package() -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let entries: [(&str, &[u8]); 7] = [
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", PACKAGE_RELS.as_bytes()),
            ("xl/workbook.xml", WORKBOOK.as_bytes()),
            ("xl/_rels/workbook.xml.rels", WORKBOOK_RELS.as_bytes()),
            ("xl/worksheets/sheet1.xml", SHEET.as_bytes()),
            ("xl/styles.xml", br#"<styleSheet/>"#),
            ("docProps/app.xml", br#"<Properties/>"#),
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

/// (a) An untouched imported inline rich-text cell is preserved byte-identically:
/// umya keeps only the last run's text, yet the cell must not be re-emitted or
/// warned about.
#[test]
fn untouched_inline_rich_text_survives_the_import_round_trip() {
    let package = rich_text_package();
    let sheet =
        crate::storage::import_spreadsheet_bytes(&package, "rich.xlsx", "owner").expect("import");
    assert_eq!(sheet.worksheets.len(), 1, "the workbook still opens");
    assert!(
        sheet.worksheets[0].data.contains_key("0,0"),
        "the rich-text cell reached the model"
    );

    let produced = crate::storage::produce_xlsx(&sheet).expect("save");
    assert_eq!(produced.plan, crate::storage::XlsxPlan::Preserve);
    let saved_sheet = part(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert_eq!(
        String::from_utf8_lossy(&saved_sheet),
        SHEET,
        "the worksheet (runs and merged range included) must stay byte-identical"
    );
    assert_eq!(produced.report.cells_reemitted, 0, "nothing was re-emitted");
    assert_eq!(
        produced.report.cells_preserved, 2,
        "both cells are verbatim"
    );
    assert!(
        !produced.report.is_degraded(),
        "no warning for an untouched rich-text cell: {:?}",
        produced.report.warnings
    );
}

/// (b) A genuine text edit cannot keep the runs: the save is refused instead
/// of flattening the rich text.
#[test]
fn edited_inline_rich_text_is_refused() {
    let package = rich_text_package();
    let mut sheet =
        crate::storage::import_spreadsheet_bytes(&package, "rich.xlsx", "owner").expect("import");
    let cell = sheet.worksheets[0]
        .data
        .get_mut("0,0")
        .expect("the rich-text cell");
    cell.typed = Some(CellValue::Text("Changed".to_string()));
    cell.value = Some("Changed".to_string());

    let error = crate::storage::produce_xlsx(&sheet).expect_err("rich-text edit must be refused");
    assert!(error.contains("inline rich-text runs"), "{error}");
    assert!(error.contains("flatten"), "{error}");
}

/// (c) The plain save response message carries the same counters as the
/// save-back path.
#[test]
fn plain_save_message_carries_the_passthrough_counts() {
    let mut report = PassthroughReport::new();
    report.cells_preserved = 7;
    report.cells_reemitted = 2;
    report.warn(
        PassthroughWarningCode::RichTextFlattened,
        "xl/worksheets/sheet1.xml",
        "A1",
        "inline runs flattened",
    );
    assert_eq!(
        crate::storage::save_message(None, Some(&report)),
        "Sheet saved successfully — cells preserved=7 re-emitted=2 warnings=1 (rich_text_flattened)"
    );
    assert_eq!(
        crate::storage::save_message(None, None),
        "Sheet saved successfully",
        "a save without a package keeps the old message"
    );
}

const ENTITY_CONTENT_TYPES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    r#"<Default Extension="xml" ContentType="application/xml"/>"#,
    r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
    r#"<Override PartName="/xl/workbook.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    r#"<Override PartName="/xl/worksheets/sheet1.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
    r#"<Override PartName="/xl/styles.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
    r#"<Override PartName="/xl/sharedStrings.xml" "#,
    r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sharedStrings+xml"/>"#,
    r#"</Types>"#
);

const ENTITY_WORKBOOK_RELS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
    r#"</Relationships>"#
);

/// The live fixture shape: a three-run cell (bold `Negrito`, plain ` e `,
/// italic `it&#225;lico`), a one-run rich cell and a `t="s"` cell, both holding
/// `M&#234;s` — entities exactly as Excel/openpyxl write them.
const ENTITY_SHEET: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
    r#"<sheetData><row r="1"><c r="A1" t="inlineStr"><is>"#,
    r#"<r><rPr><b val="1"/></rPr><t>Negrito</t></r>"#,
    r#"<r><t xml:space="preserve"> e </t></r>"#,
    r#"<r><rPr><i val="1"/></rPr><t>it&#225;lico</t></r>"#,
    r#"</is></c></row>"#,
    r#"<row r="2">"#,
    r#"<c r="B2" t="inlineStr"><is><r><rPr><b val="1"/></rPr><t>M&#234;s</t></r></is></c>"#,
    r#"<c r="C2" t="s"><v>0</v></c>"#,
    r#"</row></sheetData></worksheet>"#
);

const SHARED_STRINGS: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="1" uniqueCount="1">"#,
    r#"<si><t>M&#234;s</t></si></sst>"#
);

fn entity_package() -> Vec<u8> {
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut buffer);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);
        let entries: [(&str, &[u8]); 7] = [
            ("[Content_Types].xml", ENTITY_CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", PACKAGE_RELS.as_bytes()),
            ("xl/workbook.xml", WORKBOOK.as_bytes()),
            (
                "xl/_rels/workbook.xml.rels",
                ENTITY_WORKBOOK_RELS.as_bytes(),
            ),
            ("xl/worksheets/sheet1.xml", ENTITY_SHEET.as_bytes()),
            ("xl/sharedStrings.xml", SHARED_STRINGS.as_bytes()),
            ("xl/styles.xml", br#"<styleSheet/>"#),
        ];
        for (name, data) in entries {
            writer.start_file(name, options).expect("entry");
            writer.write_all(data).expect("write");
        }
        writer.finish().expect("finish");
    }
    buffer.into_inner()
}

/// The exact three-run cell of the live report: untouched import → export keeps
/// the worksheet and `xl/sharedStrings.xml` byte-identical, with nothing
/// re-emitted and no warning.
#[test]
fn three_run_rich_text_and_shared_strings_survive_untouched() {
    let package = entity_package();
    let sheet =
        crate::storage::import_spreadsheet_bytes(&package, "rich3.xlsx", "owner").expect("import");
    let produced = crate::storage::produce_xlsx(&sheet).expect("save");

    let worksheet = part(&produced.bytes, "xl/worksheets/sheet1.xml");
    assert_eq!(
        String::from_utf8_lossy(&worksheet),
        ENTITY_SHEET,
        "the three-run cell keeps its runs and entities"
    );
    let shared = part(&produced.bytes, "xl/sharedStrings.xml");
    assert_eq!(
        String::from_utf8_lossy(&shared),
        SHARED_STRINGS,
        "an untouched shared string is not re-encoded"
    );
    assert_eq!(produced.report.cells_reemitted, 0, "nothing is re-emitted");
    assert_eq!(
        produced.report.cells_preserved, 3,
        "all three cells are verbatim"
    );
    assert!(
        !produced.report.is_degraded(),
        "no warning for untouched rich text: {:?}",
        produced.report.warnings
    );
}

/// A single-run inline rich cell keeps its run properties when its text is
/// edited; the other three-run cell stays byte-identical.
#[test]
fn single_run_inline_rich_edit_preserves_the_run() {
    let package = entity_package();
    let mut sheet =
        crate::storage::import_spreadsheet_bytes(&package, "rich3.xlsx", "owner").expect("import");
    let cell = sheet.worksheets[0]
        .data
        .get_mut("1,1")
        .expect("the one-run rich cell");
    cell.typed = Some(CellValue::Text("Mês alterado".to_string()));
    cell.value = Some("Mês alterado".to_string());

    let produced = crate::storage::produce_xlsx(&sheet).expect("single-run rich edit succeeds");
    let bytes = part(&produced.bytes, "xl/worksheets/sheet1.xml");
    let worksheet = String::from_utf8_lossy(&bytes);
    assert!(worksheet.contains(
        r#"<c r="B2" t="inlineStr"><is><r><rPr><b val="1"/></rPr><t xml:space="preserve">Mês alterado</t></r></is></c>"#
    ), "single run properties and text must survive: {worksheet}");
    assert!(worksheet.contains(
        r#"<r><rPr><i val="1"/></rPr><t>it&#225;lico</t></r>"#
    ), "the three-run cell must stay byte-identical: {worksheet}");
    assert_eq!(produced.report.cells_reemitted, 1);
}

/// A shared-string entry with rich runs cannot be flattened by a text edit.
#[test]
fn shared_rich_text_edit_is_refused() {
    let shared_xml = concat!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<si><r><rPr><b val="1"/></rPr><t>Bold</t></r><r><t> tail</t></r></si></sst>"#
    );
    let mut shared = super::xlsx_shared_strings::SharedStrings::from_xml(Some(shared_xml));
    let sheet_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c></row></sheetData></worksheet>"#
    );
    let mut worksheet = crate::types::Worksheet::default();
    worksheet.name = "Sheet1".to_string();
    let mut cell = crate::types::CellData::default();
    cell.typed = Some(CellValue::Text("Changed".to_string()));
    worksheet.data.insert("0,0".to_string(), cell);
    let error = super::xlsx_cell_patch::patch_cells(
        sheet_xml.as_bytes(), &worksheet, "xl/worksheets/sheet1.xml", &mut shared)
        .expect_err("shared rich-text edit refused");
    assert!(error.contains("shared-string entry 0 carries rich-text runs"), "{error}");
    assert!(error.contains("flatten"), "{error}");
}

/// A single-run shared rich entry is copy-on-write: appending a new entry with
/// the new text keeps the original entry and its other cell byte-identical.
#[test]
fn shared_single_run_rich_edit_copies_entry_and_preserves_run_properties() {
    let shared_xml = concat!(
        r#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" count="2" uniqueCount="1">"#,
        r#"<si><r><rPr><i val="1"/></rPr><t xml:space="preserve">Old </t></r></si></sst>"#
    );
    let mut shared = super::xlsx_shared_strings::SharedStrings::from_xml(Some(shared_xml));
    let sheet_xml = concat!(
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>0</v></c></row>"#,
        r#"</sheetData></worksheet>"#
    );
    let mut worksheet = crate::types::Worksheet::default();
    worksheet.name = "Sheet1".to_string();
    let mut cell = crate::types::CellData::default();
    cell.typed = Some(CellValue::Text("New ".to_string()));
    worksheet.data.insert("0,0".to_string(), cell);
    let patch = super::xlsx_cell_patch::patch_cells(
        sheet_xml.as_bytes(),
        &worksheet,
        "xl/worksheets/sheet1.xml",
        &mut shared,
    )
    .expect("single-run shared rich edit");
    let ws = String::from_utf8_lossy(&patch.xml);
    assert!(ws.contains(r#"<c r="A1" t="s"><v>1</v></c>"#), "{ws}");
    assert!(ws.contains(r#"<c r="B1" t="s"><v>0</v></c>"#), "B1 keeps the original entry: {ws}");
    let rewritten = super::xlsx_shared_strings::rewrite_shared_strings(
        shared_xml,
        &shared.appended,
        shared.unique,
        2,
    )
    .expect("rewrite shared strings");
    assert!(rewritten.contains(
        r#"<si><r><rPr><i val="1"/></rPr><t xml:space="preserve">Old </t></r></si>"#
    ), "the original entry must stay byte-identical: {rewritten}");
    assert!(rewritten.contains(
        r#"<si><r><rPr><i val="1"/></rPr><t xml:space="preserve">New </t></r></si>"#
    ), "the appended entry must preserve run properties and whitespace: {rewritten}");
    assert!(rewritten.contains(r#"uniqueCount="2""#), "{rewritten}");
    assert!(rewritten.contains(r#"count="2""#), "{rewritten}");
}

/// Appending a new string must keep every existing `<si>` byte-identical and
/// only add the new entry (table attributes aside). An edited inline cell
/// keeps its inline storage instead of being moved into the shared table.
#[test]
fn appended_string_keeps_existing_entries_byte_identical() {
    let package = entity_package();
    let mut sheet =
        crate::storage::import_spreadsheet_bytes(&package, "rich3.xlsx", "owner").expect("import");
    let cell = sheet.worksheets[0]
        .data
        .get_mut("1,2")
        .expect("the shared-string cell");
    cell.typed = Some(CellValue::Text("Novo".to_string()));
    cell.value = Some("Novo".to_string());

    let produced = crate::storage::produce_xlsx(&sheet).expect("save");
    let shared =
        String::from_utf8_lossy(&part(&produced.bytes, "xl/sharedStrings.xml")).to_string();
    assert!(
        shared.contains("<si><t>M&#234;s</t></si>"),
        "the existing entry keeps its bytes: {shared}"
    );
    assert!(
        shared.contains(r#"<si><t xml:space="preserve">Novo</t></si>"#),
        "the new string is appended: {shared}"
    );
    assert!(
        shared.contains(r#"uniqueCount="2""#),
        "only the table attributes move: {shared}"
    );
    assert!(
        shared.contains(r#"count="1""#),
        "count is reconciled to the one shared-string reference: {shared}"
    );
    let worksheet =
        String::from_utf8_lossy(&part(&produced.bytes, "xl/worksheets/sheet1.xml")).to_string();
    assert!(
        worksheet.contains(r#"<c r="C2" t="s"><v>1</v></c>"#),
        "the edited shared cell references the appended entry: {worksheet}"
    );

    let mut inline_edit = crate::storage::import_spreadsheet_bytes(&package, "rich3.xlsx", "owner")
        .expect("import");
    let inline = inline_edit.worksheets[0]
        .data
        .get_mut("1,1")
        .expect("inline cell");
    inline.typed = Some(CellValue::Text("Mês alterado".to_string()));
    inline.value = Some("Mês alterado".to_string());
    let produced_inline = crate::storage::produce_xlsx(&inline_edit).expect("save inline edit");
    let inline_ws =
        String::from_utf8_lossy(&part(&produced_inline.bytes, "xl/worksheets/sheet1.xml"))
            .to_string();
    assert!(
        inline_ws.contains(r#"<c r="B2" t="inlineStr">"#),
        "an edited inline cell must stay inline: {inline_ws}"
    );
    assert!(
        inline_ws.contains("Mês alterado"),
        "the edited inline text is written: {inline_ws}"
    );
}
