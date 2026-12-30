//! #4248 — behavioral DOCX fidelity tests: formatting-only edits and
//! significant spaces survive an imported paragraph patch on real OOXML
//! packages, a no-op returns the original bytes, and only the edited run is
//! split while every untouched paragraph and package part stays byte-identical.

use super::*;
use crate::docx_fidelity::{parse_editor_paragraphs, parse_source_paragraph, CharStyle};

const NAMESPACES: &str = concat!(
    r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" "#,
    r#"xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math" "#,
    r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
    r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" "#,
    r#"xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" "#,
    r#"xmlns:v="urn:schemas-microsoft-com:vml""#
);

fn document(body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document {NAMESPACES}><w:body>{body}<w:sectPr/></w:body></w:document>"#
    )
}

fn paragraph_fragments(xml: &str) -> Vec<String> {
    scan_paragraphs(xml)
        .iter()
        .map(|span| xml[span.start..span.end].to_string())
        .collect()
}

#[test]
fn rich_parser_keeps_marks_css_marks_and_nbsp() -> Result<(), String> {
    let html = concat!(
        r#"<p><strong>Fee</strong> "#,
        r#"<span style="font-weight: 700; font-style: italic; text-decoration-line: underline;">review</span>"#,
        r#"&nbsp;now</p>"#,
        r#"<p><u>whole</u><em>italic</em><b>bold</b><i>slanted</i></p>"#
    );
    let paragraphs = parse_editor_paragraphs(html);
    assert_eq!(paragraphs.len(), 2, "two rich paragraphs expected");
    let first = paragraphs.first().ok_or("first rich paragraph")?;
    assert_eq!(first.text, "Fee review\u{00A0}now");
    assert_eq!(
        first.style_at(0),
        CharStyle {
            bold: true,
            italic: false,
            underline: false
        }
    );
    assert_eq!(
        first.style_at(3),
        CharStyle {
            bold: false,
            italic: false,
            underline: false
        }
    );
    assert_eq!(
        first.style_at(4),
        CharStyle {
            bold: true,
            italic: true,
            underline: true
        }
    );
    assert_eq!(first.style_at(10), CharStyle::default(), "nbsp stays unmarked");
    assert!(
        first
            .runs
            .iter()
            .any(|run| run.text == "review" && run.style.underline && run.style.italic),
        "CSS marks must produce a styled run: {:?}",
        first.runs
    );

    let second = paragraphs.get(1).ok_or("second rich paragraph")?;
    assert_eq!(second.text, "wholeitalicboldslanted");
    assert!(second.style_at(0).underline);
    assert!(second.style_at(5).italic && !second.style_at(5).underline);
    assert!(second.style_at(11).bold && !second.style_at(11).italic);
    assert!(second.style_at(15).italic && !second.style_at(15).underline);
    Ok(())
}

const MIXED_RUN_PARAGRAPH: &str = concat!(
    r#"<w:p w:rsidR="00C1"><w:pPr><w:pStyle w:val="Heading1"/>"#,
    r#"<w:spacing w:before="220" w:after="100"/></w:pPr>"#,
    r#"<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b/><w:sz w:val="32"/><w:lang w:val="en-US"/></w:rPr>"#,
    r#"<w:t xml:space="preserve">Fee </w:t></w:r>"#,
    r#"<w:r><w:rPr><w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="24"/><w:lang w:val="en-US"/></w:rPr>"#,
    r#"<w:t>review</w:t></w:r>"#,
    r#"<w:r><w:rPr><w:i/><w:sz w:val="20"/></w:rPr>"#,
    r#"<w:t xml:space="preserve"> notes</w:t></w:r></w:p>"#
);
const MIXED_RUN_1: &str = concat!(
    r#"<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b/><w:sz w:val="32"/><w:lang w:val="en-US"/></w:rPr>"#,
    r#"<w:t xml:space="preserve">Fee </w:t></w:r>"#
);
const MIXED_RUN_3: &str = concat!(
    r#"<w:r><w:rPr><w:i/><w:sz w:val="20"/></w:rPr>"#,
    r#"<w:t xml:space="preserve"> notes</w:t></w:r>"#
);

#[test]
fn format_only_underline_patch_preserves_adjacent_runs_and_rpr() -> Result<(), String> {
    let xml = document(&format!(
        "<w:p><w:r><w:t>Intro</w:t></w:r></w:p>{MIXED_RUN_PARAGRAPH}<w:p><w:r><w:t>Outro</w:t></w:r></w:p>"
    ));
    let html = concat!(
        "<p>Intro</p>",
        "<p><strong>Fee </strong><u>review</u><em> notes</em></p>",
        "<p>Outro</p>"
    );
    let model = crate::storage_core::html_to_paragraphs(html);
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(html));
    let patched = patched.ok_or_else(|| format!("format-only edit refused: {}", report.warning_codes()))?;
    assert_eq!(report.warnings, Vec::new());
    assert_eq!(report.preserved, 2);
    assert_eq!(report.re_emitted, 1);

    let before = paragraph_fragments(&xml);
    let after = paragraph_fragments(&patched);
    assert_eq!(after.len(), before.len());
    assert_eq!(after[0], before[0], "previous paragraph is byte-identical");
    assert_eq!(after[2], before[2], "following paragraph is byte-identical");

    let middle = after.get(1).ok_or("middle paragraph")?;
    assert!(middle.contains(MIXED_RUN_1), "first adjacent run lost: {middle}");
    assert!(middle.contains(MIXED_RUN_3), "last adjacent run lost: {middle}");
    assert!(
        middle.contains(r#"<w:pPr><w:pStyle w:val="Heading1"/><w:spacing w:before="220" w:after="100"/></w:pPr>"#),
        "paragraph style and spacing must stay: {middle}"
    );
    assert_eq!(middle.matches("<w:u ").count(), 1, "only review is underlined: {middle}");
    assert!(
        middle.contains(r#"<w:rFonts w:ascii="Arial" w:hAnsi="Arial"/><w:sz w:val="24"/><w:u w:val="single"/><w:lang w:val="en-US"/></w:rPr><w:t>review</w:t>"#),
        "font, size, language and schema-ordered underline must stay: {middle}"
    );

    let spans = scan_paragraphs(&patched);
    let span = spans.get(1).ok_or("middle span")?;
    let source = parse_source_paragraph(&patched, span.start, span.end);
    let desired = parse_editor_paragraphs(html);
    let rich = desired.get(1).ok_or("rich middle paragraph")?;
    assert_eq!(source.display_text, "Fee review notes");
    assert_eq!(source.styles, rich.styles, "effective styles must match the editor selection");
    Ok(())
}

const SINGLE_CALIBRI_RUN: &str = concat!(
    r#"<w:p><w:pPr><w:pStyle w:val="Title"/><w:spacing w:before="160" w:after="260"/></w:pPr>"#,
    r#"<w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri"/><w:b/><w:color w:val="000000"/><w:sz w:val="48"/><w:lang w:val="en"/></w:rPr>"#,
    r#"<w:t xml:space="preserve">Fee review</w:t></w:r></w:p>"#
);

#[test]
fn underline_subselection_splits_only_that_run_and_keeps_rpr() -> Result<(), String> {
    let xml = document(SINGLE_CALIBRI_RUN);
    let html = "<p><strong>Fee <u>review</u></strong></p>";
    let model = crate::storage_core::html_to_paragraphs(html);
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(html));
    let patched = patched.ok_or_else(|| format!("underline selection refused: {}", report.warning_codes()))?;
    assert_eq!(report.re_emitted, 1);

    let original_rpr = r#"<w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri"/><w:b/><w:color w:val="000000"/><w:sz w:val="48"/><w:lang w:val="en"/></w:rPr>"#;
    assert!(
        patched.contains(&format!(r#"{original_rpr}<w:t xml:space="preserve">Fee </w:t>"#)),
        "unselected part must keep the original rPr and space: {patched}"
    );
    assert!(
        patched.contains(r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:eastAsia="Calibri"/><w:b/><w:color w:val="000000"/><w:sz w:val="48"/><w:u w:val="single"/><w:lang w:val="en"/></w:rPr><w:t>review</w:t>"#),
        "selected part must add underline and retain font/color/size/lang: {patched}"
    );
    assert_eq!(patched.matches("<w:u ").count(), 1, "underline only over review: {patched}");

    let spans = scan_paragraphs(&patched);
    let span = spans.first().ok_or("title span")?;
    let source = parse_source_paragraph(&patched, span.start, span.end);
    let desired = parse_editor_paragraphs(html);
    let rich = desired.first().ok_or("rich title")?;
    assert_eq!(source.display_text, "Fee review");
    assert_eq!(source.styles, rich.styles);
    Ok(())
}

#[test]
fn underline_removal_splits_only_selected_part_and_keeps_other_properties() -> Result<(), String> {
    let xml = document(concat!(
        r#"<w:p><w:r><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b/><w:sz w:val="30"/><w:u w:val="single"/><w:lang w:val="en"/></w:rPr>"#,
        r#"<w:t>Fee review</w:t></w:r></w:p>"#
    ));
    let html = "<p><strong>Fee <u>review</u></strong></p>";
    let model = crate::storage_core::html_to_paragraphs(html);
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(html));
    let patched = patched.ok_or_else(|| format!("underline removal refused: {}", report.warning_codes()))?;
    assert_eq!(
        patched.matches("<w:u ").count(),
        2,
        "explicit none plus surviving single underline: {patched}"
    );
    assert!(
        patched.contains(r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b/><w:sz w:val="30"/><w:u w:val="none"/><w:lang w:val="en"/></w:rPr><w:t xml:space="preserve">Fee </w:t>"#),
        "removed underline must write explicit none and keep font/bold/size/lang: {patched}"
    );
    assert!(
        patched.contains(r#"<w:rFonts w:ascii="Calibri" w:hAnsi="Calibri"/><w:b/><w:sz w:val="30"/><w:u w:val="single"/><w:lang w:val="en"/></w:rPr><w:t>review</w:t>"#),
        "selected part keeps all original properties: {patched}"
    );
    let spans = scan_paragraphs(&patched);
    let span = spans.first().ok_or("span")?;
    let source = parse_source_paragraph(&patched, span.start, span.end);
    let rich = parse_editor_paragraphs(html);
    assert_eq!(source.styles, rich.first().ok_or("rich")?.styles);
    Ok(())
}

#[test]
fn significant_spaces_are_patched_exactly_and_get_xml_space() -> Result<(), String> {
    let xml = document(r#"<w:p><w:r><w:t>Fee review</w:t></w:r></w:p>"#);
    let cases = [
        ("Fee  review", "Fee  review"),
        (" Fee review", " Fee review"),
        ("Fee review ", "Fee review "),
        ("Fee&nbsp;review", "Fee\u{00A0}review"),
    ];
    for (html_inner, expected) in cases {
        let html = format!("<p>{html_inner}</p>");
        let model = crate::storage_core::html_to_paragraphs(&html);
        let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(&html));
        let patched = patched
            .ok_or_else(|| format!("space edit {expected:?} refused: {}", report.warning_codes()))?;
        assert_eq!(report.re_emitted, 1, "space edit {expected:?}");
        assert!(
            patched.contains(&format!(r#"<w:t xml:space="preserve">{expected}</w:t>"#)),
            "expected exact text with xml:space for {expected:?}: {patched}"
        );
        let spans = scan_paragraphs(&patched);
        let span = spans.first().ok_or("span")?;
        let source = parse_source_paragraph(&patched, span.start, span.end);
        assert_eq!(source.display_text, expected, "exact code points must survive");
    }

    let two_runs = document(concat!(
        r#"<w:p><w:r><w:t xml:space="preserve">Fee </w:t></w:r>"#,
        r#"<w:r><w:t>review</w:t></w:r></w:p>"#
    ));
    let boundary_cases = [
        ("Fee  review", r#"<w:t xml:space="preserve">Fee </w:t>"#, r#"<w:t xml:space="preserve"> review</w:t>"#),
        (" Fee review", r#"<w:t xml:space="preserve"> Fee </w:t>"#, r#"<w:t>review</w:t>"#),
        ("Fee review ", r#"<w:t xml:space="preserve">Fee </w:t>"#, r#"<w:t xml:space="preserve">review </w:t>"#),
    ];
    for (text, first_expected, second_expected) in boundary_cases {
        let html = format!("<p>{text}</p>");
        let model = crate::storage_core::html_to_paragraphs(&html);
        let (patched, report) = patch_document_xml_with_content(&two_runs, &model, Some(&html));
        let patched = patched
            .ok_or_else(|| format!("boundary edit {text:?} refused: {}", report.warning_codes()))?;
        assert_eq!(report.re_emitted, 1, "boundary edit {text:?}");
        assert!(patched.contains(first_expected), "first run for {text:?}: {patched}");
        assert!(patched.contains(second_expected), "second run for {text:?}: {patched}");
    }
    Ok(())
}

#[test]
fn rich_editor_refuses_hyperlink_and_formatting_run_crossings() -> Result<(), String> {
    let cases = [
        (
            "hyperlink",
            r#"<w:p><w:r><w:t>AB</w:t></w:r><w:hyperlink r:id="rId4"><w:r><w:t>CD</w:t></w:r></w:hyperlink></w:p>"#,
            "<p>AZh1D</p>",
        ),
        (
            "runs",
            r#"<w:p><w:r><w:rPr><w:b/></w:rPr><w:t>AB</w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>CD</w:t></w:r></w:p>"#,
            "<p><strong>AZruns1</strong><em>D</em></p>",
        ),
    ];
    for (label, body, html) in cases {
        let xml = document(body);
        let model = crate::storage_core::html_to_paragraphs(html);
        let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(html));
        assert!(patched.is_none(), "{label} crossing must refuse");
        assert!(report.is_refused(), "{label} report must be refused");
        assert_eq!(report.warning_codes(), "unpatchable_paragraph", "{label}");
    }
    Ok(())
}

#[test]
fn rich_editor_plain_bold_replacement_keeps_hyperlink_bytes() -> Result<(), String> {
    let link = r#"<w:hyperlink r:id="rId4"><w:r><w:rPr><w:u w:val="single"/></w:rPr><w:t>Link</w:t></w:r></w:hyperlink>"#;
    let xml = document(&format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:rPr><w:b/></w:rPr><w:t>Tax</w:t></w:r>{link}</w:p>"#
    ));
    let html = "<h1><strong>Fee &amp; VAT</strong><u>Link</u></h1>";
    let model = crate::storage_core::html_to_paragraphs(html);
    let (patched, report) = patch_document_xml_with_content(&xml, &model, Some(html));
    let patched = patched.ok_or_else(|| report.warning_codes())?;
    assert_eq!(report.warnings, Vec::new());
    assert!(
        patched.contains(r#"<w:r><w:rPr><w:b/></w:rPr><w:t>Fee &amp; VAT</w:t></w:r>"#),
        "bold target run must keep rPr and escape once: {patched}"
    );
    assert!(!patched.contains("&amp;amp;"), "ampersand escaped twice: {patched}");
    assert!(patched.contains(link), "adjacent hyperlink must stay byte-identical: {patched}");
    Ok(())
}
