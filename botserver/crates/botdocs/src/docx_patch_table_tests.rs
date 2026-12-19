//! #4210 — table style and empty rows/cells on the DOCX patch path.
//!
//! Untouched or paragraph-edited tables keep their `w:tblPr`/`w:tblStyle` and
//! empty `<w:tr>`/`<w:tc>` bytes. Edits that only change table style or the
//! empty row/cell structure are refused with a typed warning instead of being
//! silently dropped from the saved package.

use super::*;
use std::io::{Cursor, Read, Write};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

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
fn added_populated_row_is_refused_even_with_a_paragraph_edit() -> Result<(), String> {
    let (xml, _) = table_document();
    let model = vec!["Before".to_string(), "Header edited".to_string(), "After".to_string()];
    let html = matching_html().replace(
        "</tbody></table>",
        &format!(
            r#"<tr><td style="{}"><p>Populated row</p></td></tr></tbody></table>"#,
            CELL_STYLE
        ),
    );
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
    assert!(patched.is_none(), "an added populated row must refuse the whole patch");
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::TableStructureChange { table: 0 }]
    );
    assert_eq!(report.warning_codes(), "table_structure_change");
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
fn deleting_a_whole_table_is_refused_instead_of_silently_ignored() -> Result<(), String> {
    let (xml, model) = table_document();
    let (patched, report) =
        patch_document_xml_with_content(&xml, &model, Some("<p>Before</p><p>After</p>"));
    assert!(patched.is_none(), "a deleted table must not save as a no-op");
    assert_eq!(
        report.warnings,
        vec![DocxPatchWarning::TableStructureChange { table: 0 }]
    );
    Ok(())
}

const IMPORTED_NS: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

fn imported_table_package() -> Result<(Vec<u8>, String), String> {
    let document_xml = format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<w:document {IMPORTED_NS}><w:body>"#,
            r#"<w:p><w:r><w:t>Before</w:t></w:r></w:p>"#,
            r#"<w:tbl w:tblCaption="Imported &amp; styled">"#,
            r#"<w:tblPr><w:tblStyle w:val="TableGrid"/>"#,
            r#"<w:tblW w:w="6000" w:type="dxa"/>"#,
            r#"<w:tblLayout w:type="fixed"/>"#,
            r#"<w:tblLook w:val="04A0" w:firstRow="1"/>"#,
            r#"<w:tblBorders>"#,
            r#"<w:top w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:left w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:bottom w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:right w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:insideH w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"<w:insideV w:val="single" w:sz="4" w:space="0" w:color="112233"/>"#,
            r#"</w:tblBorders></w:tblPr>"#,
            r#"<w:tblGrid><w:gridCol w:w="2000"/><w:gridCol w:w="4000"/></w:tblGrid>"#,
            r#"<w:tr><w:trPr><w:tblHeader/></w:trPr>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>"#,
            r#"<w:shd w:val="clear" w:color="auto" w:fill="D9E2F3"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Header</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Value</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>"#,
            r#"<w:gridSpan w:val="2"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Wide</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/>"#,
            r#"<w:vMerge w:val="restart"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Merged</w:t></w:r></w:p></w:tc>"#,
            r#"<w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>kept</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:tcW w:w="2000" w:type="dxa"/><w:vMerge/></w:tcPr>"#,
            r#"<w:p/></w:tc><w:tc><w:tcPr><w:tcW w:w="4000" w:type="dxa"/></w:tcPr>"#,
            r#"<w:p><w:r><w:t>Right</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"</w:tbl><w:p><w:r><w:t>After</w:t></w:r></w:p>"#,
            r#"</w:body></w:document>"#
        ),
        IMPORTED_NS = IMPORTED_NS
    );
    let seed = docx_rs::Docx::new()
        .add_paragraph(docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text("seed")))
        .build();
    let mut cursor = Cursor::new(Vec::new());
    seed.pack(&mut cursor)
        .map_err(|error| format!("pack seed: {error}"))?;
    let seed = cursor.into_inner();
    let mut archive = ZipArchive::new(Cursor::new(seed)).map_err(|error| format!("zip: {error}"))?;
    let mut out = Cursor::new(Vec::new());
    {
        let mut writer = ZipWriter::new(&mut out);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|error| format!("entry: {error}"))?;
            let name = entry.name().map_err(|error| format!("name: {error}"))?.to_string();
            let mut content = Vec::new();
            entry
                .read_to_end(&mut content)
                .map_err(|error| format!("read {name}: {error}"))?;
            if name.ends_with('/') {
                continue;
            }
            writer
                .start_file(name.as_str(), options)
                .map_err(|error| format!("start {name}: {error}"))?;
            let bytes = if name == "word/document.xml" {
                document_xml.as_bytes()
            } else {
                content.as_slice()
            };
            writer
                .write_all(bytes)
                .map_err(|error| format!("write {name}: {error}"))?;
        }
        writer.finish().map_err(|error| format!("finish: {error}"))?;
    }
    let package = out.into_inner();
    let html = crate::storage_docx::convert_docx_to_html(&package)
        .map_err(|error| format!("import html: {error}"))?;
    Ok((package, html))
}

#[test]
fn imported_word_table_cell_edit_patches_and_keeps_table_properties() -> Result<(), String> {
    let (original, html) = imported_table_package()?;
    assert!(html.contains("data-grid=\"2000 4000\""), "import metadata present: {html}");
    assert!(html.contains("aria-label=\"Imported &amp; styled\""), "caption present: {html}");
    assert!(html.contains("data-docs-tbl-repeat=\"1\""), "repeating header present: {html}");
    let edited_html = html.replace("kept", "kept edited");
    assert_ne!(edited_html, html);
    let model = crate::storage_core::html_to_paragraphs(&edited_html);
    let outcome = patch_docx_with_content(&original, &model, &edited_html)
        .map_err(|error| error.code().to_string())?;
    assert!(
        outcome.report.warnings.is_empty(),
        "one-cell edit on an imported table must patch, warnings: {}",
        outcome.report.warning_codes()
    );
    let bytes = outcome.bytes.ok_or("the imported table save must produce bytes")?;
    let saved_xml = crate::ooxml::main_document_xml(&bytes)
        .map_err(|error| format!("read saved xml: {error}"))?;
    assert!(saved_xml.contains("kept edited"), "cell text edit landed");
    assert!(saved_xml.contains("TableGrid"), "table style kept: {saved_xml}");
    assert!(saved_xml.contains("D9E2F3"), "cell shading kept: {saved_xml}");
    assert!(saved_xml.contains("gridSpan"), "merged cell kept: {saved_xml}");
    assert!(saved_xml.contains("tblHeader"), "repeating header kept: {saved_xml}");
    Ok(())
}

#[test]
fn imported_word_table_style_edit_patches_tblpr_and_keeps_cells() -> Result<(), String> {
    let (original, html) = imported_table_package()?;
    let edited_html = html.replace(
        r#"class="docs-table"#,
        r#"class="docs-table docs-tbl-style-accent"#,
    );
    assert_ne!(edited_html, html);
    let model = crate::storage_core::html_to_paragraphs(&edited_html);
    let outcome = patch_docx_with_content(&original, &model, &edited_html)
        .map_err(|error| error.code().to_string())?;
    assert!(
        outcome.report.warnings.is_empty(),
        "style edit must patch: {}",
        outcome.report.warning_codes()
    );
    let bytes = outcome.bytes.ok_or("style edit must produce bytes")?;
    let saved_xml = crate::ooxml::main_document_xml(&bytes)
        .map_err(|error| format!("read saved xml: {error}"))?;
    assert!(saved_xml.contains("<w:tblBorders>"), "table borders written: {saved_xml}");
    assert!(saved_xml.contains("4472C4"), "accent border colour written");
    assert!(saved_xml.contains("TableGrid"), "existing table style kept");
    assert!(saved_xml.contains("D9E2F3"), "untouched cell shading kept");
    assert!(saved_xml.contains("gridSpan"), "merged cell kept");
    assert!(saved_xml.contains("tblHeader"), "repeating header kept");
    assert!(saved_xml.contains("<w:t>Header</w:t>"), "cell text untouched");
    Ok(())
}

#[test]
fn imported_word_table_cell_format_edit_patches_only_the_edited_cell() -> Result<(), String> {
    let (original, html) = imported_table_package()?;
    let edited_html = html.replacen("D9E2F3", "123456", 1);
    assert_ne!(edited_html, html, "fixture carries the imported cell fill");
    let model = crate::storage_core::html_to_paragraphs(&edited_html);
    let outcome = patch_docx_with_content(&original, &model, &edited_html)
        .map_err(|error| error.code().to_string())?;
    assert!(
        outcome.report.warnings.is_empty(),
        "cell fill edit must patch: {}",
        outcome.report.warning_codes()
    );
    let bytes = outcome.bytes.ok_or("cell fill edit must produce bytes")?;
    let saved_xml = crate::ooxml::main_document_xml(&bytes)
        .map_err(|error| format!("read saved xml: {error}"))?;
    assert!(saved_xml.contains(r#"w:fill="123456""#), "new fill written: {saved_xml}");
    assert!(!saved_xml.contains("D9E2F3"), "old direct fill replaced");
    assert!(saved_xml.contains("TableGrid"), "table style kept");
    assert!(saved_xml.contains("gridSpan"), "merged cell kept");
    assert!(saved_xml.contains("tblHeader"), "repeating header kept");
    Ok(())
}

#[test]
fn imported_word_table_merge_edit_is_refused_as_structure_change() -> Result<(), String> {
    let (original, html) = imported_table_package()?;
    let edited_html = html.replacen(r#" colspan="2""#, "", 1);
    assert_ne!(edited_html, html);
    let model = crate::storage_core::html_to_paragraphs(&edited_html);
    let outcome = patch_docx_with_content(&original, &model, &edited_html)
        .map_err(|error| error.code().to_string())?;
    assert!(!outcome.patched(), "a merge edit must not be silently dropped");
    assert_eq!(
        outcome.report.warnings,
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
        r#"class="docs-table docs-tbl-style-unsupported""#,
    );
    let outcome = patch_docx_with_content(&original, &model, &html)
        .map_err(|error| error.code().to_string())?;
    assert!(!outcome.patched(), "an unsupported table style edit must be refused");
    assert_eq!(
        outcome.report.warnings,
        vec![DocxPatchWarning::TableStyleChange { table: 0 }]
    );
    assert!(outcome.bytes.is_none());
    Ok(())
}
