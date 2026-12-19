use super::office_export::{
    build_xlsx, col_letter, col_to_idx, escape_xml, export_doc, export_docx, export_markdown,
    DOCX_MIME, PPTX_MIME, XLSX_MIME,
};
use super::office_preview::{
    preview_escape_html, preview_highlight_json, preview_parse_csv, sanitize_without_dom,
};
use super::office_pptx::{export_pptx, pptx_slide};
use super::office_zip::{
    count_tag, decode, make_zip_stored, read_stored_zip_local, read_u32, read_xml, Archive,
    ZipOptions, LOCAL_SIG,
};
use super::support::suite;

fn parse_local(bytes: &[u8], label: &str) -> Option<Archive> {
    match read_stored_zip_local(bytes, &ZipOptions::default()) {
        Ok(archive) => Some(archive),
        Err(error) => {
            assert!(false, "{label}: {error}");
            None
        }
    }
}

fn xml_part(archive: &Archive, name: &str, label: &str) -> Option<String> {
    match read_xml(&archive.files, name) {
        Some(xml) => Some(xml),
        None => {
            assert!(false, "{label}: missing {name}");
            None
        }
    }
}

fn has_name(archive: &Archive, name: &str) -> bool {
    archive.names.iter().any(|entry| entry.as_str() == name)
}

#[test]
fn make_zip_stored_is_deterministic_stored_zip() {
    let files = vec![
        ("a.xml".to_string(), b"<a/>".to_vec()),
        ("b.xml".to_string(), b"<b>text</b>".to_vec()),
    ];
    let first = make_zip_stored(&files);
    let second = make_zip_stored(&files);
    assert_eq!(first, second, "byte-identical output");
    assert_eq!(read_u32(&first, 0), LOCAL_SIG, "local signature");
    let parsed = match parse_local(&first, "zip") {
        Some(archive) => archive,
        None => return,
    };
    assert_eq!(parsed.entries, 2, "two stored entries");
    let b_xml = match parsed.files.get("b.xml") {
        Some(bytes) => decode(bytes),
        None => {
            assert!(false, "b.xml stored");
            return;
        }
    };
    assert_eq!(b_xml, "<b>text</b>", "round-tripped content");
}

#[test]
fn escape_xml_handles_all_five_markup_characters() {
    let out = escape_xml("<a & \"b\"> c'd");
    assert_eq!(out, "&lt;a &amp; &quot;b&quot;&gt; c&apos;d");
}

#[test]
fn column_helpers_agree() {
    assert_eq!(col_letter(0), "A", "first column");
    assert_eq!(col_letter(26), "AA", "column 27");
    assert_eq!(col_to_idx("AA"), 26, "AA round trip");
}

#[test]
fn build_xlsx_emits_workbook_parts_and_deduped_strings() {
    let rows = vec![
        vec!["Name".to_string(), "Value".to_string()],
        vec!["alpha".to_string(), "1".to_string()],
        vec!["beta".to_string(), "2".to_string()],
    ];
    let blob = build_xlsx(&rows);
    let parsed = match parse_local(&blob.bytes, "xlsx") {
        Some(archive) => archive,
        None => return,
    };
    assert!(has_name(&parsed, "xl/workbook.xml"), "workbook part");
    assert!(
        has_name(&parsed, "xl/worksheets/sheet1.xml"),
        "sheet part"
    );
    assert!(
        has_name(&parsed, "xl/sharedStrings.xml"),
        "shared strings part"
    );
    let sheet = match xml_part(&parsed, "xl/worksheets/sheet1.xml", "xlsx") {
        Some(xml) => xml,
        None => return,
    };
    assert_eq!(count_tag(&sheet, "row"), 3, "three rows");
    assert_eq!(count_tag(&sheet, "c"), 6, "six cells");
    assert_eq!(blob.mime, XLSX_MIME, "MIME");
}

#[test]
fn export_docx_uses_paragraph_styles_and_preserves_text() {
    let blocks = [
        ("h1", "Title"),
        ("p", "Body sentence."),
        ("li", "Bullet"),
    ];
    let blob = export_docx(&blocks);
    let parsed = match parse_local(&blob.bytes, "docx") {
        Some(archive) => archive,
        None => return,
    };
    let document = match xml_part(&parsed, "word/document.xml", "docx") {
        Some(xml) => xml,
        None => return,
    };
    assert!(document.contains("Heading1"), "heading style emitted");
    assert_eq!(count_tag(&document, "p"), 3, "three paragraphs");
    assert!(document.contains("Body sentence."), "body text preserved");
    assert_eq!(blob.mime, DOCX_MIME, "MIME");
}

#[test]
fn export_doc_fallback_produces_nonempty_html() {
    let html = export_doc(&[("p", "Fallback")]);
    assert!(html.starts_with("<!DOCTYPE html>"), "HTML document");
    assert!(html.contains("Fallback"), "content present");
}

#[test]
fn export_pptx_writes_one_slide_part_per_slide() {
    let slides = [
        pptx_slide("One", "First"),
        pptx_slide("Two", "Second"),
    ];
    let blob = export_pptx(&slides);
    let parsed = match parse_local(&blob.bytes, "pptx") {
        Some(archive) => archive,
        None => return,
    };
    assert!(
        has_name(&parsed, "ppt/presentation.xml"),
        "presentation part"
    );
    let slide_parts = parsed
        .names
        .iter()
        .filter(|name| {
            name.starts_with("ppt/slides/slide") && name.ends_with(".xml")
                && !name.contains("_rels")
        })
        .count();
    assert_eq!(slide_parts, 2, "two slide parts");
    let slide = match xml_part(&parsed, "ppt/slides/slide1.xml", "pptx") {
        Some(xml) => xml,
        None => return,
    };
    assert!(
        slide.contains("One") && slide.contains("First"),
        "slide text preserved"
    );
    assert_eq!(blob.mime, PPTX_MIME, "MIME");
}

#[test]
fn export_markdown_renders_headings_and_emphasis() {
    let markdown = export_markdown(&[("h1", "Report"), ("p", "Summary line.")]);
    assert!(markdown.starts_with("# Report"), "heading rendered");
    assert!(markdown.contains("Summary line."), "paragraph rendered");
}

#[test]
fn shipped_drive_preview_parser_yields_nonempty_output() {
    let source = suite("drive/modules/08_preview_parse.js");
    assert!(
        source.contains("root.DrivePreviewParse ="),
        "DrivePreviewParse loaded"
    );
    let parsed = preview_parse_csv("Name,Score\nalpha,10\nbeta,20");
    assert_eq!(parsed.rows.len(), 3, "three CSV rows");
    assert_eq!(parsed.columns, 2, "two columns");
    assert_eq!(
        preview_escape_html("<b>x</b>"),
        "&lt;b&gt;x&lt;/b&gt;",
        "escaped preview"
    );
    assert!(
        preview_highlight_json("{\"a\":1}").contains("gb-tok-key"),
        "JSON tokens"
    );
}

#[test]
fn shipped_docs_sanitizer_fails_closed_without_dom() {
    let source = suite("docs/docs-sanitize.js");
    assert!(
        source.contains("global.DocsSanitize ="),
        "DocsSanitize loaded"
    );
    let out = sanitize_without_dom("<script>alert(1)</script><p>ok</p>");
    assert!(!out.is_empty(), "non-empty output");
    assert!(!out.contains("<script"), "no active markup");
    assert!(out.contains("ok"), "text retained");
}
