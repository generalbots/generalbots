use super::{filename_slug, parse_format, render_export, ExportDoc, ExportFormat};
use std::io::Read;

fn sample_doc() -> ExportDoc {
    ExportDoc {
        title: "Weekly <Minutes> & Notes".to_string(),
        content: "Decision: ship the guide, \"today\".\nAction: review <draft>.".to_string(),
        kind: "minutes".to_string(),
        status: "approved".to_string(),
        version: 2,
        updated_at: "2026-12-26T10:00:00+00:00".to_string(),
    }
}

#[test]
fn formats_parse_case_insensitively_and_reject_unknown() {
    assert_eq!(parse_format(None), Some(ExportFormat::Txt));
    assert_eq!(parse_format(Some("TXT")), Some(ExportFormat::Txt));
    assert_eq!(parse_format(Some("md")), Some(ExportFormat::Markdown));
    assert_eq!(parse_format(Some("csv")), Some(ExportFormat::Csv));
    assert_eq!(parse_format(Some("docx")), Some(ExportFormat::Docx));
    assert_eq!(parse_format(Some("pdf")), Some(ExportFormat::Pdf));
    assert_eq!(parse_format(Some("exe")), None);
    assert_eq!(parse_format(Some("../x")), None);
}

#[test]
fn text_markdown_and_csv_include_document_metadata() {
    let doc = sample_doc();
    let txt = String::from_utf8_lossy(
        &render_export(ExportFormat::Txt, &doc).unwrap_or_default(),
    )
    .to_string();
    assert!(txt.contains("Weekly <Minutes> & Notes"));
    assert!(txt.contains("approved"));
    assert!(txt.contains("Decision: ship the guide"));

    let md = String::from_utf8_lossy(
        &render_export(ExportFormat::Markdown, &doc).unwrap_or_default(),
    )
    .to_string();
    assert!(md.starts_with("# Weekly <Minutes> & Notes"));
    assert!(md.contains("- **Version:** 2"));

    let csv = String::from_utf8_lossy(
        &render_export(ExportFormat::Csv, &doc).unwrap_or_default(),
    )
    .to_string();
    assert!(csv.starts_with("title,kind,status,version,updated_at,content\n"));
    assert!(csv.contains("\"Weekly <Minutes> & Notes\""));
    assert!(csv.contains("\"\"today\"\""));
}

#[test]
fn docx_is_a_valid_zip_with_escaped_document_xml() {
    let doc = sample_doc();
    let bytes = render_export(ExportFormat::Docx, &doc).unwrap_or_default();
    assert!(bytes.starts_with(b"PK"));
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("docx zip");
    let mut xml = String::new();
    archive
        .by_name("word/document.xml")
        .expect("document part")
        .read_to_string(&mut xml)
        .expect("read document xml");
    assert!(xml.contains("Weekly &lt;Minutes&gt; &amp; Notes"));
    assert!(xml.contains("Decision: ship the guide, &quot;today&quot;."));
    assert!(archive.by_name("_rels/.rels").is_ok());
    assert!(archive.by_name("[Content_Types].xml").is_ok());
}

#[test]
fn pdf_has_header_trailer_and_escaped_text() {
    let doc = sample_doc();
    let bytes = render_export(ExportFormat::Pdf, &doc).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.starts_with("%PDF-1.4\n"));
    assert!(text.contains("Weekly <Minutes> & Notes"));
    assert!(text.contains("startxref"));
    assert!(text.trim_end().ends_with("%%EOF"));
    assert!(text.contains("/Type /Catalog"));
}

#[test]
fn filename_slug_is_ascii_and_safe() {
    assert_eq!(filename_slug("Weekly <Minutes> & Notes"), "weekly-minutes-notes");
    assert_eq!(filename_slug("../../etc/passwd"), "etc-passwd");
    assert_eq!(filename_slug("???"), "minutes");
    assert!(filename_slug(&"a".repeat(200)).len() <= 60);
}

#[test]
fn format_metadata_is_correct() {
    assert_eq!(ExportFormat::Txt.content_type(), "text/plain; charset=utf-8");
    assert_eq!(ExportFormat::Docx.extension(), "docx");
    assert_eq!(
        ExportFormat::Pdf.content_type(),
        "application/pdf"
    );
}
