//! #4210 — table style and empty rows/cells on the DOCX patch path.
//!
//! Untouched or paragraph-edited tables keep their `w:tblPr`/`w:tblStyle` and
//! empty `<w:tr>`/`<w:tc>` bytes. Edits that only change table style or the
//! empty row/cell structure are refused with a typed warning instead of being
//! silently dropped from the saved package.

use super::*;
use std::io::{Cursor, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml""#
);

const TABLE_PROPERTIES: &str = concat!(
    r#"<w:tblPr><w:tblStyle w:val="TableGrid"/>"#,
    r#"<w:tblW w:w="5000" w:type="pct"/></w:tblPr>"#
);
const EMPTY_CELL_ROW: &str = r#"<w:tr><w:tc><w:tcPr/><w:p/></w:tc></w:tr>"#;
const EMPTY_ROW: &str = r#"<w:tr><w:trPr/></w:tr>"#;
const CELL_STYLE: &str =
    r#"border:1px solid #ccc;padding:8px;vertical-align:top;overflow-wrap:anywhere"#;

fn table_document() -> (String, Vec<String>) {
    let table = format!(
        concat!(
            r#"<w:tbl>{}<w:tblGrid><w:gridCol w:w="2000"/></w:tblGrid>"#,
            r#"<w:tr><w:tc><w:tcPr/><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#,
            r#"<w:r><w:t>Header</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"{}"#,
            r#"{}"#,
            r#"</w:tbl>"#
        ),
        TABLE_PROPERTIES, EMPTY_CELL_ROW, EMPTY_ROW
    );
    let body = format!(
        "<w:p><w:r><w:t>Before</w:t></w:r></w:p>{table}<w:p><w:r><w:t>After</w:t></w:r></w:p>"
    );
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NAMESPACES}><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    (xml, vec!["Before".to_string(), "Header".to_string(), "After".to_string()])
}

fn matching_html() -> String {
    format!(
        concat!(
            r#"<p>Before</p><table style="border-collapse: collapse; width: 100%;" "#,
            r#"class="docs-table" data-docs-tables-id="dt1" "#,
            r#"data-docx-tbl-style="TableGrid"><tbody>"#,
            r#"<tr><td style="{}"><p>Header</p></td></tr>"#,
            r#"<tr><td style="{}"><p><br></p></td></tr>"#,
            r#"<tr></tr></tbody></table><p>After</p>"#
        ),
        CELL_STYLE, CELL_STYLE
    )
}

fn package(xml: &str) -> Result<Vec<u8>, String> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, content) in [
        ("[Content_Types].xml", "<Types/>"),
        ("word/styles.xml", "<w:styles/>"),
        (DOCUMENT_PART, xml),
    ] {
        writer
            .start_file(name, options)
            .map_err(|error| format!("start {name}: {error}"))?;
        writer
            .write_all(content.as_bytes())
            .map_err(|error| format!("write {name}: {error}"))?;
    }
    let cursor = writer.finish().map_err(|error| format!("finish: {error}"))?;
    Ok(cursor.into_inner())
}

#[test]
fn untouched_table_save_keeps_style_empty_cell_and_empty_row_bytes() -> Result<(), String> {
    let (xml, model) = table_document();
    let html = matching_html();
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    let patched = patched.ok_or_else(|| format!("untouched save refused: {}", report.warning_codes()))?;

    assert_eq!(patched, xml, "an untouched save must splice nothing");
    assert_eq!(report.warnings, Vec::new());
    assert_eq!(report.preserved, 3);
    assert_eq!(report.re_emitted, 0);
    assert!(patched.contains(TABLE_PROPERTIES), "tblPr/tblStyle kept");
    assert!(patched.contains(r#"<w:tblStyle w:val="TableGrid"/>"#));
    assert!(patched.contains(EMPTY_CELL_ROW), "empty cell row kept verbatim");
    assert!(patched.contains(EMPTY_ROW), "empty row kept verbatim");
    Ok(())
}

#[test]
fn edited_table_text_keeps_style_and_empty_rows_and_cells() -> Result<(), String> {
    let (xml, _) = table_document();
    let model = vec!["Before".to_string(), "Header edited".to_string(), "After".to_string()];
    let html = matching_html();
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    let patched = patched.ok_or_else(|| format!("edit refused: {}", report.warning_codes()))?;

    assert!(report.warnings.is_empty(), "warnings: {}", report.warning_codes());
    assert_eq!(report.preserved, 2);
    assert_eq!(report.re_emitted, 1);
    assert!(patched.contains(r#"<w:t>Header edited</w:t>"#));
    assert!(
        patched.contains(r#"<w:pPr><w:pStyle w:val="Heading1"/></w:pPr>"#),
        "cell paragraph properties survive: {patched}"
    );
    assert!(
        patched.contains(TABLE_PROPERTIES),
        "tblPr/tblStyle must survive a cell text edit: {patched}"
    );
    assert!(
        patched.contains(EMPTY_CELL_ROW),
        "empty row/cell bytes must survive a cell text edit: {patched}"
    );
    assert!(
        patched.contains(EMPTY_ROW),
        "empty row bytes must survive a cell text edit: {patched}"
    );
    Ok(())
}

#[test]
fn edited_table_style_is_refused_with_a_typed_warning() -> Result<(), String> {
    let (xml, model) = table_document();
    let html = matching_html().replace(
        r#"class="docs-table""#,
        r#"class="docs-table docs-tbl-style-grid""#,
    );
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    assert!(patched.is_none(), "an unsupported style edit must not patch");
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::TableStyleChange { table: 0 }]
    );
    assert_eq!(report.warning_codes(), "table_style_change");
    assert!(report.is_refused());
    Ok(())
}

#[test]
fn edited_inline_table_style_is_refused() -> Result<(), String> {
    let (xml, model) = table_document();
    let html = matching_html().replace("width: 100%;", "width: 50%;");
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    assert!(patched.is_none());
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::TableStyleChange { table: 0 }]
    );
    Ok(())
}

#[test]
fn removed_empty_row_is_refused_instead_of_silently_kept() -> Result<(), String> {
    let (xml, model) = table_document();
    let html = matching_html().replace("<tr></tr>", "");
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    assert!(patched.is_none(), "an empty-row deletion must not be ignored");
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::TableStructureChange { table: 0 }]
    );
    assert_eq!(report.warning_codes(), "table_structure_change");
    Ok(())
}

#[test]
fn added_empty_row_is_refused_even_with_a_paragraph_edit() -> Result<(), String> {
    let (xml, _) = table_document();
    let model = vec!["Before".to_string(), "Header".to_string(), "After edited".to_string()];
    let html = matching_html().replace(
        "</tbody></table>",
        &format!(r#"<tr><td style="{}"><p><br></p></td></tr></tbody></table>"#, CELL_STYLE),
    );
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    assert!(patched.is_none(), "an added empty row must refuse the whole patch");
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::TableStructureChange { table: 0 }]
    );
    Ok(())
}

#[test]
fn changed_empty_cell_shape_is_refused() -> Result<(), String> {
    let (xml, model) = table_document();
    let html = matching_html().replace(
        r#"<tr><td style="border:1px solid #ccc;padding:8px;vertical-align:top;overflow-wrap:anywhere"><p><br></p></td></tr>"#,
        "",
    );
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    assert!(patched.is_none(), "a removed empty cell must not be ignored");
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::TableStructureChange { table: 0 }]
    );
    Ok(())
}

#[test]
fn package_patch_refuses_table_style_and_keeps_original_bytes() -> Result<(), String> {
    let (xml, model) = table_document();
    let original = package(&xml)?;
    let html = matching_html().replace(
        r#"class="docs-table""#,
        r#"class="docs-table docs-tbl-style-accent""#,
    );
    let outcome = patch_docx_with_content(&original, &model, &html)
        .map_err(|error| error.code().to_string())?;
    assert!(!outcome.patched(), "a table style edit must be refused");
    assert_eq!(
        outcome.report.warnings,
        vec![DocxPatchWarning::TableStyleChange { table: 0 }]
    );
    assert!(outcome.bytes.is_none());
    Ok(())
}
