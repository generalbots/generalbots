//! Upload policy tests (#2132): magic-byte/extension agreement, filename
//! sanitization, size caps and archive inspection.

use super::*;
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::Json;
use std::io::Cursor;

const PNG: &[u8] = &[0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];
const PDF: &[u8] = b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n";
const OLE: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0, 0, 0];

/// These tests exercise name/type/size rules, not the malware gate. An
/// explicit scanner-free policy keeps them deterministic whether or not a
/// process-wide scanner is installed; #2598 coverage is tested separately.
fn validate_without_scanner(
    class: UploadClass,
    filename: &str,
    content_type: &str,
    data: &[u8],
) -> Result<ValidatedUpload, UploadError> {
    let policy = HostileFilePolicy {
        require_malware_scanner: false,
        ..HostileFilePolicy::default()
    };
    validate_upload_with_policy(class, filename, content_type, data, &policy)
}

fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        let options = zip::write::FileOptions::<()>::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer
            .start_file(*name, options)
            .expect("test zip entry must start");
        std::io::Write::write_all(&mut writer, body).expect("test zip entry must write");
    }
    writer.finish().expect("test zip must finish").into_inner()
}

fn docx() -> Vec<u8> {
    zip_with(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("word/document.xml", b"<w:document/>"),
    ])
}

#[test]
fn a_real_png_is_accepted() {
    let upload =
        validate_without_scanner(UploadClass::ChatAttachment, "photo.png", "image/png", PNG)
            .expect("a real PNG must be accepted");

    assert_eq!(upload.extension, "png");
    assert_eq!(upload.mime, "image/png");
    assert_eq!(upload.size, PNG.len());
}

#[test]
fn a_png_whose_bytes_are_a_pdf_is_rejected() {
    let error =
        validate_without_scanner(UploadClass::ChatAttachment, "photo.png", "image/png", PDF)
            .expect_err("a PNG extension over PDF bytes must be refused");

    assert!(
        matches!(error, UploadError::TypeMismatch { .. }),
        "expected TypeMismatch, got {error:?}"
    );
    assert_eq!(error.status(), StatusCode::BAD_REQUEST);
}

#[test]
fn an_unknown_extension_is_rejected() {
    let error = validate_without_scanner(UploadClass::Drive, "payload.qqq", "", PNG)
        .expect_err("an unknown extension must be refused");

    assert!(
        matches!(error, UploadError::UnknownExtension { .. }),
        "expected UnknownExtension, got {error:?}"
    );
}

#[test]
fn a_double_extension_is_rejected() {
    // The last extension decides: `.html` is not on any image allowlist.
    let error =
        validate_without_scanner(UploadClass::ChatAttachment, "a.png.html", "image/png", PNG)
            .expect_err("a double extension must be refused");

    assert!(
        matches!(error, UploadError::ExtensionNotAllowed { .. }),
        "expected ExtensionNotAllowed, got {error:?}"
    );
}

#[test]
fn blocked_executable_extensions_are_rejected_before_any_other_check() {
    for name in [
        "shell.php",
        "page.jsp",
        "setup.exe",
        "lib.so",
        "run.sh",
        "macro.docm",
    ] {
        let error = validate_without_scanner(UploadClass::Drive, name, "", PDF)
            .expect_err("an executable extension must be refused");
        assert!(
            matches!(error, UploadError::ExtensionBlocked { .. }),
            "{name}: expected ExtensionBlocked, got {error:?}"
        );
    }
}

#[test]
fn an_extension_outside_the_endpoint_allowlist_is_rejected() {
    let error = validate_without_scanner(
        UploadClass::SpreadsheetImport,
        "clip.mp4",
        "video/mp4",
        b"ftyp",
    )
    .expect_err("the spreadsheet importer must refuse video");

    assert!(matches!(error, UploadError::ExtensionNotAllowed { .. }));
}

#[test]
fn a_declared_type_that_contradicts_the_extension_is_rejected() {
    let error = validate_without_scanner(
        UploadClass::ChatAttachment,
        "photo.png",
        "application/pdf",
        PNG,
    )
    .expect_err("a declared type must agree with the extension");

    assert!(matches!(error, UploadError::TypeMismatch { .. }));
}

#[test]
fn an_oversized_upload_is_refused() {
    let limits = limits_for(UploadClass::Image);
    let big = vec![0u8; limits.max_bytes + 1];

    let error = validate_without_scanner(UploadClass::Image, "avatar.png", "image/png", &big)
        .expect_err("an oversized image must be refused");

    assert!(matches!(error, UploadError::TooLarge { .. }));
    assert_eq!(error.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[test]
fn a_content_length_over_the_cap_is_refused_before_buffering() {
    let mut headers = HeaderMap::new();
    headers.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&(max_bytes(UploadClass::ChatAttachment) + 1).to_string())
            .expect("test header"),
    );

    let error = check_declared_length(UploadClass::ChatAttachment, &headers)
        .expect_err("an oversized Content-Length must be refused");

    assert!(matches!(error, UploadError::TooLarge { .. }));
}

#[test]
fn a_content_length_within_the_cap_passes() {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from_static("1024"));

    assert!(check_declared_length(UploadClass::ChatAttachment, &headers).is_ok());
    assert!(check_declared_length(UploadClass::ChatAttachment, &HeaderMap::new()).is_ok());
}

#[test]
fn filenames_are_reduced_to_a_safe_basename() {
    let upload = validate_without_scanner(
        UploadClass::ChatAttachment,
        "../../etc/pa\"sswd.png",
        "image/png",
        PNG,
    )
    .expect("a traversing name must be sanitized, not trusted");

    assert_eq!(upload.filename, "passwd.png");
}

#[test]
fn a_hidden_or_empty_filename_is_rejected() {
    for name in ["", ".env", "..", "   "] {
        let error = validate_without_scanner(UploadClass::Drive, name, "", PNG)
            .expect_err("an unsafe filename must be refused");
        assert!(
            matches!(
                error,
                UploadError::FilenameInvalid | UploadError::UnknownExtension { .. }
            ),
            "{name}: got {error:?}"
        );
    }
}

#[test]
fn xlsb_uploads_require_a_zip_in_drive_and_sheet_import() {
    let bytes = zip_with(&[
        ("[Content_Types].xml", b"<Types/>"),
        ("xl/workbook.bin", &[0x83, 0x01, 0]),
    ]);
    let declared = "application/vnd.ms-excel.sheet.binary.macroEnabled.12";
    for class in [UploadClass::Drive, UploadClass::SpreadsheetImport] {
        let upload = validate_without_scanner(class, "book.xlsb", declared, &bytes);
        assert!(upload.is_ok(), "{class:?}: {upload:?}");
        assert!(matches!(
            validate_without_scanner(class, "book.xlsb", declared, PDF),
            Err(UploadError::TypeMismatch { .. })
        ));
    }
    assert!(!limits_for(UploadClass::ChatAttachment).allows_extension("xlsb"));
}

#[test]
fn a_docx_container_is_accepted_and_must_be_a_real_zip() {
    let bytes = docx();
    let declared = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";

    // The container check is what this test covers; keep it independent of the
    // fail-closed malware requirement (no scanner is registered in unit tests).
    let policy = HostileFilePolicy {
        require_malware_scanner: false,
        ..HostileFilePolicy::default()
    };
    let upload = validate_upload_with_policy(
        UploadClass::DocumentImport,
        "report.docx",
        declared,
        &bytes,
        &policy,
    )
    .expect("a real DOCX must be accepted");
    assert_eq!(upload.extension, "docx");

    // Same extension and declared type, but the bytes are not a zip at all.
    let error = validate_upload_with_policy(
        UploadClass::DocumentImport,
        "report.docx",
        declared,
        PDF,
        &policy,
    )
    .expect_err("a DOCX that is not a zip must be refused");
    assert!(matches!(error, UploadError::TypeMismatch { .. }));
}

#[test]
fn a_zip_with_an_escaping_entry_name_is_refused() {
    let bytes = zip_with(&[("../../etc/passwd", b"root")]);

    let error =
        validate_without_scanner(UploadClass::Drive, "archive.zip", "application/zip", &bytes)
            .expect_err("a zip-slip entry must be refused");

    assert!(
        matches!(error, UploadError::ArchiveUnsafe { .. }),
        "expected ArchiveUnsafe, got {error:?}"
    );
}

#[test]
fn legacy_office_ole_files_are_accepted() {
    let upload = validate_without_scanner(UploadClass::Drive, "old.doc", "application/msword", OLE)
        .expect("an OLE2 document must be accepted");

    assert_eq!(upload.mime, "application/msword");
}

#[test]
fn html_is_only_accepted_where_the_endpoint_asks_for_it() {
    let page = b"<!DOCTYPE html><html><body>hi</body></html>";

    let error =
        validate_without_scanner(UploadClass::ChatAttachment, "page.html", "text/html", page)
            .expect_err("a chat attachment must never be HTML");
    assert!(matches!(error, UploadError::ExtensionNotAllowed { .. }));

    let upload =
        validate_without_scanner(UploadClass::DocumentImport, "page.html", "text/html", page)
            .expect("the document importer accepts HTML explicitly");
    assert_eq!(upload.extension, "html");
}

#[test]
fn svg_is_refused_where_the_endpoint_does_not_accept_it() {
    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"/></svg>"#;

    // Chat attachments never accept SVG.
    let error = validate_without_scanner(
        UploadClass::ChatAttachment,
        "logo.svg",
        "image/svg+xml",
        svg,
    )
    .expect_err("a chat attachment must never be SVG");
    assert!(matches!(error, UploadError::ExtensionNotAllowed { .. }));

    // Drive accepts it (the designers save SVG) but only real SVG bytes: an
    // HTML document renamed `.svg` is refused, and so is a script payload.
    let upload = validate_without_scanner(UploadClass::Drive, "logo.svg", "image/svg+xml", svg)
        .expect("a real SVG must be accepted by Drive");
    assert_eq!(upload.mime, "image/svg+xml");

    let error = validate_without_scanner(
        UploadClass::Drive,
        "logo.svg",
        "image/svg+xml",
        b"<!DOCTYPE html><html><body>x</body></html>",
    )
    .expect_err("HTML bytes named .svg must be refused");
    assert!(matches!(error, UploadError::TypeMismatch { .. }));
}

#[test]
fn every_class_refuses_the_empty_payload() {
    for class in [
        UploadClass::Drive,
        UploadClass::ChatAttachment,
        UploadClass::KnowledgeBase,
        UploadClass::DocumentImport,
        UploadClass::SpreadsheetImport,
        UploadClass::PresentationImport,
        UploadClass::ProjectImport,
        UploadClass::Evidence,
        UploadClass::VideoMedia,
        UploadClass::Image,
    ] {
        let error = validate_without_scanner(class, "file.png", "image/png", &[])
            .expect_err("an empty payload must be refused");
        assert_eq!(error, UploadError::Empty);
    }
}

#[test]
fn the_rejection_body_carries_a_stable_code_and_a_message() {
    let error = UploadError::TypeMismatch {
        expected: "image/png".to_string(),
        detected: "application/pdf".to_string(),
    };
    let headers = HeaderMap::new();
    let (status, Json(body)) = rejection_json(&error, &headers);

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], "error-file-content-mismatch");
    assert!(body["message"].as_str().is_some_and(|m| !m.is_empty()));
}

#[test]
fn the_drive_accepts_extensionless_text_artifacts() {
    // `LICENSE`, `Makefile`, `Dockerfile` are normal Drive files.
    let upload = validate_without_scanner(UploadClass::Drive, "LICENSE", "", b"MIT License\n")
        .expect("an extensionless text file must be accepted by Drive");
    assert_eq!(upload.filename, "LICENSE");
    assert_eq!(upload.extension, "");
    assert_eq!(upload.mime, "text/plain");

    // The same name carrying a binary payload is refused.
    let elf = [0x7F, 0x45, 0x4C, 0x46, 2, 1, 1, 0];
    let error = validate_without_scanner(UploadClass::Drive, "Makefile", "", &elf)
        .expect_err("an extensionless binary must be refused");
    assert!(matches!(error, UploadError::TypeMismatch { .. }));
}

#[test]
fn a_hidden_drive_file_with_a_known_extension_is_accepted() {
    let upload = validate_without_scanner(
        UploadClass::Drive,
        "Desktop/.gbdesktop.json",
        "application/json",
        br#"{"version":1}"#,
    )
    .expect("the desktop sync file must be storable");

    assert_eq!(upload.filename, ".gbdesktop.json");
    assert_eq!(upload.extension, "json");
}

#[test]
fn text_with_newlines_and_accents_is_still_text() {
    // A CSV/ICS/Markdown upload is full of newlines and may be UTF-8: the
    // magic-byte check must not mistake that for binary.
    let csv = "nome,cidade\nJoão,São Paulo\n".as_bytes();
    let upload = validate_without_scanner(
        UploadClass::SpreadsheetImport,
        "contatos.csv",
        "text/csv",
        csv,
    )
    .expect("a UTF-8 CSV with newlines must be accepted");
    assert_eq!(upload.mime, "text/csv");

    let ical = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n";
    validate_without_scanner(
        UploadClass::CalendarImport,
        "agenda.ics",
        "text/calendar",
        ical,
    )
    .expect("an iCalendar body must be accepted");
}

#[test]
fn client_mime_aliases_are_canonicalized() {
    // Browsers send `audio/x-wav`, `image/jpg` and `application/x-zip-compressed`.
    let wav = b"RIFF\x24\x00\x00\x00WAVEfmt ";
    validate_without_scanner(UploadClass::ChatAttachment, "nota.wav", "audio/x-wav", wav)
        .expect("audio/x-wav must be accepted for .wav");

    let png_alias = validate_without_scanner(UploadClass::Image, "avatar.jpg", "image/jpg", PNG);
    assert!(
        png_alias.is_err(),
        "an image/jpg claim over PNG bytes must fail"
    );
}

#[test]
fn password_protected_ooxml_is_reported_as_encrypted_before_the_magic_check() {
    // #2522 — CFB/OLE magic under a zip-based Office extension is a
    // password-protected package. It must reach the actionable
    // `ArchiveEncrypted` refusal instead of the generic magic-byte mismatch.
    let declared = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    let error = validate_without_scanner(UploadClass::DocumentImport, "report.docx", declared, OLE)
        .expect_err("a CFB-wrapped DOCX must be refused as encrypted");
    assert_eq!(error, UploadError::ArchiveEncrypted);

    let xlsx = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
    let error = validate_without_scanner(UploadClass::SpreadsheetImport, "report.xlsx", xlsx, OLE)
        .expect_err("a CFB-wrapped XLSX must be refused as encrypted");
    assert_eq!(error, UploadError::ArchiveEncrypted);
}

#[test]
fn cfb_bytes_with_a_legacy_office_extension_keep_their_current_behavior() {
    // A legacy `.doc` is itself a genuine OLE2 compound file, so the same CFB
    // magic is legitimate and must NOT be reported as encrypted.
    let result = validate_without_scanner(UploadClass::Drive, "old.doc", "application/msword", OLE);
    assert!(result.is_ok(), "legacy OLE .doc stays accepted: {result:?}");
}

#[test]
fn cfb_bytes_with_a_non_office_extension_are_not_treated_as_encrypted() {
    // The helper requires a zip-based Office extension; a mislabeled binary
    // must still fail the ordinary magic-byte check, not look encrypted.
    let error =
        validate_without_scanner(UploadClass::ChatAttachment, "payload.png", "image/png", OLE)
            .expect_err("CFB bytes named .png are a type mismatch");
    assert!(
        matches!(error, UploadError::TypeMismatch { .. }),
        "expected TypeMismatch, got {error:?}"
    );
    assert!(!matches!(error, UploadError::ArchiveEncrypted));
}

#[test]
fn a_normal_zip_docx_still_passes_the_early_password_check() {
    // A genuine (unencrypted) zip-based DOCX must not trip the new early
    // password-container check. A policy without the malware requirement keeps
    // the test independent of process-wide scanner configuration.
    let declared = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
    let policy = HostileFilePolicy {
        require_malware_scanner: false,
        ..HostileFilePolicy::default()
    };
    let bytes = docx();
    let upload = validate_upload_with_policy(
        UploadClass::DocumentImport,
        "report.docx",
        declared,
        &bytes,
        &policy,
    )
    .expect("a real DOCX must still be accepted");
    assert_eq!(upload.extension, "docx");
}

#[test]
fn tzst_and_tlz4_drive_uploads_are_accepted() {
    let zstd = [0x28, 0xB5, 0x2F, 0xFD, 0, 0, 0, 0];
    let upload = validate_without_scanner(
        UploadClass::Drive,
        "bundle.tzst",
        "application/zstd",
        &zstd,
    )
    .expect("a .tzst upload must pass the Drive next extension and the zstd magic gate");
    assert_eq!(upload.extension, "tzst");
    assert_eq!(upload.mime, "application/zstd");

    let lz4 = [0x04, 0x22, 0x4D, 0x18, 0, 0, 0, 0];
    let upload = validate_without_scanner(
        UploadClass::Drive,
        "bundle.tlz4",
        "application/x-lz4",
        &lz4,
    )
    .expect("a .tlz4 upload must pass the Drive next extension and the lz4 magic gate");
    assert_eq!(upload.extension, "tlz4");
    assert_eq!(upload.mime, "application/x-lz4");
}
