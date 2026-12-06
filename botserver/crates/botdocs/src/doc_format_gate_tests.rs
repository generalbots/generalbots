//! #3269 — the DOCX format gate: accepted only when the bytes are real OOXML,
//! every legacy/other payload refused by magic with a typed code.

use super::*;
use std::io::{Cursor, Write};

fn zip_with(entries: &[(&str, Vec<u8>, bool)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body, stored) in entries {
        let method = if *stored {
            zip::CompressionMethod::Stored
        } else {
            zip::CompressionMethod::Deflated
        };
        let options = zip::write::FileOptions::<()>::default().compression_method(method);
        writer.start_file(*name, options).expect("zip entry");
        writer.write_all(body).expect("zip body");
    }
    writer.finish().expect("finish zip").into_inner()
}

fn real_docx(text: &str) -> Vec<u8> {
    use docx_rs::{Docx, Paragraph, Run};
    let docx = Docx::new().add_paragraph(Paragraph::new().add_run(Run::new().add_text(text)));
    let mut buffer = Cursor::new(Vec::new());
    docx.build().pack(&mut buffer).expect("pack the DOCX");
    buffer.into_inner()
}

fn odt_zip() -> Vec<u8> {
    zip_with(&[
        (
            "mimetype",
            b"application/vnd.oasis.opendocument.text".to_vec(),
            true,
        ),
        (
            "content.xml",
            b"<office:document-content><office:body><office:text/></office:body></office:document-content>".to_vec(),
            false,
        ),
    ])
}

#[test]
fn a_real_docx_is_accepted() {
    let bytes = real_docx("hello");
    assert_eq!(detect(&bytes), DetectedFormat::Docx);
    assert_eq!(accept_docx(&bytes, "alice.gbai", "report.docx"), Ok(()));
}

#[test]
fn an_odt_zip_is_refused_with_its_own_code() {
    let refusal = accept_docx(&odt_zip(), "alice.gbai", "notes.odt").expect_err("ODT refused");
    assert_eq!(refusal.code(), "doc_format_odt");
    assert_eq!(refusal.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(refusal.detected, DetectedFormat::Odt);
    assert_eq!(refusal.body()["detected_format"], "odt");
    assert_eq!(refusal.body()["code"], "doc_format_odt");
}

#[test]
fn an_odt_without_a_mimetype_entry_is_still_odt() {
    let bytes = zip_with(&[
        ("content.xml", b"<office:document-content/>".to_vec(), false),
        (
            "META-INF/manifest.xml",
            b"<manifest:manifest/>".to_vec(),
            false,
        ),
    ]);
    assert_eq!(detect(&bytes), DetectedFormat::Odt);
    assert_eq!(
        accept_docx(&bytes, "alice.gbai", "notes.odt")
            .expect_err("ODT refused")
            .code(),
        "doc_format_odt"
    );
}

#[test]
fn legacy_doc_cdf_is_refused_as_doc() {
    let bytes = vec![0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0, 0, 0];
    let refusal = accept_docx(&bytes, "alice.gbai", "letter.doc").expect_err("legacy doc refused");
    assert_eq!(refusal.code(), "doc_format_unsupported");
    assert_eq!(refusal.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(refusal.detected, DetectedFormat::Doc);
    assert_eq!(refusal.body()["detected_format"], "doc");
}

#[test]
fn rtf_is_refused() {
    let bytes = b"{\\rtf1\\ansi\\deff0 {\\fonttbl {\\f0 Times;}}\\f0 Hello}";
    let refusal = accept_docx(bytes, "alice.gbai", "letter.rtf").expect_err("RTF refused");
    assert_eq!(refusal.code(), "doc_format_unsupported");
    assert_eq!(refusal.detected, DetectedFormat::Rtf);
    assert_eq!(refusal.body()["detected_format"], "rtf");
}

#[test]
fn pdf_is_refused_as_pdf() {
    let refusal = accept_docx(b"%PDF-1.7\n...", "alice.gbai", "scan.pdf").expect_err("PDF refused");
    assert_eq!(refusal.detected, DetectedFormat::Pdf);
    assert_eq!(refusal.code(), "doc_format_unsupported");
}

#[test]
fn a_docx_name_with_odt_bytes_is_refused_by_magic_not_extension() {
    let bytes = odt_zip();
    let refusal = accept_docx(&bytes, "alice.gbai", "users/alice/report.docx")
        .expect_err("the magic wins over the extension");
    assert_eq!(refusal.code(), "doc_format_odt");
    assert_eq!(refusal.detected, DetectedFormat::Odt);
    assert_eq!(refusal.extension, "docx", "the claimed extension is echoed");
    assert_eq!(
        refusal.body()["target"]["path"],
        "users/alice/report.docx",
        "the refusal names the object it refused"
    );
    assert_eq!(refusal.body()["target"]["bucket"], "alice.gbai");
}

#[test]
fn an_unrelated_zip_is_refused_as_zip() {
    let bytes = zip_with(&[("xl/workbook.xml", b"<workbook/>".to_vec(), false)]);
    let refusal = accept_docx(&bytes, "alice.gbai", "book.docx").expect_err("xlsx refused");
    assert_eq!(refusal.detected, DetectedFormat::Zip);
    assert_eq!(refusal.code(), "doc_format_unsupported");
}

#[test]
fn the_refusal_is_a_415_with_the_supported_formats() {
    let (status, axum::Json(body)) =
        FormatRefusal::refuse(b"{\\rtf1 hello}", "b", "a.rtf").into_response();
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE);
    assert_eq!(body["supported_formats"], serde_json::json!(["docx"]));
    assert_eq!(body["code"], "doc_format_unsupported");
}

#[test]
fn a_docx_name_with_odt_bytes_is_not_dispatched_to_the_docx_parser_on_import() {
    // The import path routes by magic: the ODT converter gets ODT bytes even
    // when the upload is named `.docx`, so the DOCX parser never sees them.
    let odt = odt_zip();
    assert_eq!(
        crate::handlers_api::import::detect_import_format("upload.docx", &odt),
        "odt"
    );
    assert_eq!(
        crate::handlers_api::import::detect_import_format("upload.docx", &real_docx("x")),
        "docx"
    );
    assert_eq!(
        crate::handlers_api::import::detect_import_format("upload.docx", b"{\\rtf1 x}"),
        "rtf"
    );
    assert_eq!(
        crate::handlers_api::import::detect_import_format(
            "upload.docx",
            &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
        ),
        "doc"
    );
}
