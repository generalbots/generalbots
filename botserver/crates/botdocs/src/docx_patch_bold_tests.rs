//! D04 — explicit bold toggle and refusal cases for character properties.

use super::*;
use crate::docx_fidelity::fields::ToggleState;
use crate::docx_fidelity::{parse_source_paragraph_with_styles, StyleTable};
use std::io::Cursor;

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#
);

fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NAMESPACES}><w:body>{body}<w:sectPr/></w:body></w:document>"#
    )
}

const BOLD_STYLES: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
    r#"<w:docDefaults><w:rPrDefault><w:rPr><w:b w:val="0"/></w:rPr></w:rPrDefault></w:docDefaults>"#,
    r#"<w:style w:type="character" w:styleId="BoldChar"><w:name w:val="Bold Char"/>"#,
    r#"<w:rPr><w:b/></w:rPr></w:style>"#,
    r#"</w:styles>"#
);

fn bold_inherited_document() -> String {
    document(concat!(
        r#"<w:p>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="BoldChar"/><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/><w:lang w:val="en-US"/></w:rPr><w:t>Alpha</w:t></w:r>"#,
        r#"<w:r><w:rPr><w:rStyle w:val="BoldChar"/><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/><w:lang w:val="en-US"/></w:rPr><w:t xml:space="preserve"> Beta</w:t></w:r>"#,
        r#"</w:p>"#
    ))
}

fn styles_package(xml: &str) -> Result<Vec<u8>, String> {
    let seed = docx_rs::Docx::new()
        .add_paragraph(docx_rs::Paragraph::new().add_run(docx_rs::Run::new().add_text("seed")))
        .build();
    let mut cursor = Cursor::new(Vec::new());
    seed.pack(&mut cursor)
        .map_err(|error| format!("pack seed: {error}"))?;
    let seed = cursor.into_inner();
    crate::package_zip::rewrite_package(
        &seed,
        &[DOCUMENT_PART, "word/styles.xml"],
        |name, _content| match name {
            DOCUMENT_PART => Ok(Some(xml.as_bytes().to_vec())),
            "word/styles.xml" => Ok(Some(BOLD_STYLES.as_bytes().to_vec())),
            _ => Ok(None),
        },
    )
    .map_err(|error| format!("rewrite package: {error}"))
}

#[test]
fn inherited_bold_run_can_be_explicitly_unbolded_without_changing_sibling()
-> Result<(), String> {
    let xml = bold_inherited_document();
    let package = styles_package(&xml)?;
    let imported = crate::storage_docx::convert_docx_to_html(&package)?;
    assert!(
        imported.contains("<strong>Alpha</strong>") && imported.contains("<strong> Beta</strong>"),
        "converter must resolve inherited bold so a no-op import matches source: {imported}"
    );
    let desired_html =
        r#"<p><span style="font-weight: normal">Alpha</span><strong> Beta</strong></p>"#;
    let model = crate::storage_core::html_to_paragraphs(desired_html);
    let outcome = patch_docx_with_content(&package, &model, desired_html)
        .map_err(|error| error.code().to_string())?;
    let patched = outcome.bytes.ok_or_else(|| {
        format!("unbold edit refused: {}", outcome.report.warning_codes())
    })?;
    assert_eq!(outcome.report.warnings, Vec::new());
    let after_xml = crate::ooxml::main_document_xml(&patched)?;
    crate::docx_fidelity::validate_package_fidelity(&package, &patched)
        .map_err(|errors| errors.join("; "))?;
    assert!(
        after_xml.contains(
            r#"<w:rStyle w:val="BoldChar"/><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b w:val="0"/><w:sz w:val="24"/><w:lang w:val="en-US"/></w:rPr><w:t>Alpha</w:t>"#
        ),
        "explicit off must be schema-ordered and keep style/font/size/lang: {after_xml}"
    );
    let sibling = r#"<w:r><w:rPr><w:rStyle w:val="BoldChar"/><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/><w:lang w:val="en-US"/></w:rPr><w:t xml:space="preserve"> Beta</w:t></w:r>"#;
    assert!(
        after_xml.contains(sibling),
        "sibling using the same shared style must stay byte-identical: {after_xml}"
    );
    assert_eq!(
        BOLD_STYLES.matches("<w:b/>").count(),
        1,
        "shared styles.xml stays untouched"
    );

    let table = StyleTable::from_xml(BOLD_STYLES);
    let spans = crate::docx_patch::scan_paragraphs(&after_xml);
    let span = spans.first().ok_or("paragraph span")?;
    let source = parse_source_paragraph_with_styles(&after_xml, span.start, span.end, &table);
    assert_eq!(source.runs.len(), 2);
    assert_eq!(source.runs[0].bold_state, ToggleState::Off);
    assert!(!source.runs[0].style.bold);
    assert_eq!(source.runs[1].bold_state, ToggleState::Missing);
    assert!(source.runs[1].style.bold, "sibling still inherits bold");

    let reopened = crate::storage_docx::convert_docx_to_html(&patched)?;
    assert!(
        reopened.contains(">Alpha<strong> Beta</strong>") || reopened.contains("Alpha<strong> Beta</strong>"),
        "reopened effective style must keep Alpha normal and Beta bold: {reopened}"
    );
    assert!(
        !reopened.contains("<strong>Alpha</strong>"),
        "the unbolded run must not render strong after reopen: {reopened}"
    );
    Ok(())
}

#[test]
fn plain_bold_on_then_off_keeps_other_properties_and_schema_order() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:sz w:val="24"/><w:lang w:val="en-US"/></w:rPr>"#,
        r#"<w:t>Plain</w:t></w:r></w:p>"#
    ));
    let on_html = "<p><strong>Plain</strong></p>";
    let on_model = crate::storage_core::html_to_paragraphs(on_html);
    let (on_xml, on_report) =
        patch_document_xml_with_content(&xml, &on_model, Some(on_html));
    let on_xml = on_xml.ok_or_else(|| format!("bold on refused: {}", on_report.warning_codes()))?;
    assert!(
        on_xml.contains(
            r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b/><w:sz w:val="24"/><w:lang w:val="en-US"/>"#
        ),
        "bold on must be schema ordered and keep font/size/lang: {on_xml}"
    );

    let off_html = "<p>Plain</p>";
    let off_model = crate::storage_core::html_to_paragraphs(off_html);
    let (off_xml, off_report) =
        patch_document_xml_with_content(&on_xml, &off_model, Some(off_html));
    let off_xml =
        off_xml.ok_or_else(|| format!("bold off refused: {}", off_report.warning_codes()))?;
    assert!(
        off_xml.contains(
            r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b w:val="0"/><w:sz w:val="24"/><w:lang w:val="en-US"/>"#
        ),
        "bold off must write explicit off instead of deleting evidence: {off_xml}"
    );
    assert_eq!(off_xml.matches("<w:b").count(), 1, "{off_xml}");
    Ok(())
}

#[test]
fn duplicate_conflicting_bold_properties_are_refused() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:r><w:rPr><w:b/><w:b w:val="0"/></w:rPr><w:t>Bad</w:t></w:r></w:p>"#
    ));
    let html = "<p><strong>Bad</strong></p>";
    let model = crate::storage_core::html_to_paragraphs(html);
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(html));
    assert!(patched.is_none(), "conflicting duplicate w:b must refuse");
    assert_eq!(report.warning_codes(), "unpatchable_paragraph");
    let spans = crate::docx_patch::scan_paragraphs(&xml);
    let source = crate::docx_fidelity::parse_source_paragraph(&xml, spans[0].start, spans[0].end);
    assert!(
        source.runs[0].rpr_error.is_some(),
        "source parser must record the conflicting rPr"
    );
    Ok(())
}

#[test]
fn unknown_revision_markup_in_paragraph_or_rpr_is_refused() -> Result<(), String> {
    let ppr_xml = document(concat!(
        r#"<w:p><w:pPr><w:pPrChange w:id="1" w:author="Rev" w:date="2026-01-01T00:00:00Z"><w:pPr/></w:pPrChange></w:pPr>"#,
        r#"<w:r><w:t>Tracked</w:t></w:r></w:p>"#
    ));
    let html = "<p><strong>Tracked</strong></p>";
    let model = crate::storage_core::html_to_paragraphs(html);
    let (patched, report) = patch_document_xml_with_content(&ppr_xml, &model, Some(html));
    assert!(patched.is_none(), "pPrChange revision markup must refuse");
    assert_eq!(report.warning_codes(), "unpatchable_paragraph");

    let rpr_xml = document(concat!(
        r#"<w:p><w:r><w:rPr><w:rPrChange w:id="2" w:author="Rev" w:date="2026-01-01T00:00:00Z"><w:rPr/></w:rPrChange></w:rPr>"#,
        r#"<w:t>Tracked</w:t></w:r></w:p>"#
    ));
    let (patched, report) = patch_document_xml_with_content(&rpr_xml, &model, Some(html));
    assert!(patched.is_none(), "rPrChange revision markup must refuse");
    assert_eq!(report.warning_codes(), "unpatchable_paragraph");
    let spans = crate::docx_patch::scan_paragraphs(&rpr_xml);
    let source =
        crate::docx_fidelity::parse_source_paragraph(&rpr_xml, spans[0].start, spans[0].end);
    assert!(source.runs[0].rpr_error.is_some());
    Ok(())
}
