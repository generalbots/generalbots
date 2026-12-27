use super::*;

use std::io::{Cursor, Write};

fn clean_docx() -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::FileOptions::<()>::default()
        .compression_method(zip::CompressionMethod::Stored);
    writer
        .start_file("word/document.xml", options)
        .expect("clean entry start");
    writer
        .write_all(b"<w:document/>")
        .expect("clean entry write");
    writer.finish().expect("clean zip finish").into_inner()
}

#[test]
fn hostile_gate_accepts_clean_upload_with_cancellable_scanner() {
    let bytes = clean_docx();
    let cancel = CancelSignal::new();
    let scanner_impl =
        |_bytes: &[u8], _name: &str, _cancel: &CancelSignal| MalwareScanDecision::Clean {
            scanner: "test-av".to_string(),
        };
    let scanner: &CancellableMalwareScanner = &scanner_impl;
    let report = inspect_hostile_upload_with_cancellable_scanner(
        &bytes,
        "clean.docx",
        &HostileFilePolicy::default(),
        scanner,
        &cancel,
    )
    .expect("clean upload must be accepted with a clean scanner");
    assert_eq!(report.entry_count, 1);
    assert_eq!(report.compressed_bytes, bytes.len());
    assert_eq!(
        report.malware_scan,
        MalwareScanDecision::Clean {
            scanner: "test-av".to_string()
        }
    );
}

#[test]
fn cancelled_scan_fails_closed_with_typed_upload_error() {
    let bytes = clean_docx();
    let cancel = CancelSignal::new();
    cancel.cancel();
    let error = inspect_hostile_upload_with_clamav_cancel(
        &bytes,
        "clean.docx",
        &HostileFilePolicy::default(),
        &cancel,
    )
    .expect_err("a cancelled scan must refuse the upload");
    assert_eq!(error, UploadError::MalwareScanFailed);
    for decision in [
        scan_with_clamav_cancellable(&bytes, "clean.docx", &cancel),
        scan_reader_with_clamav_cancellable(Cursor::new(bytes), "clean.docx", &cancel),
    ] {
        match decision {
            MalwareScanDecision::Failed { detail } => {
                assert!(
                    detail.contains("cancelled after 0 bytes"),
                    "unexpected cancellation detail: {detail}"
                );
            }
            other => panic!("cancelled scan must be Failed, got {other:?}"),
        }
    }
}

#[test]
fn oversize_upload_is_refused_by_existing_policy_before_scanning() {
    let bytes = clean_docx();
    let policy = HostileFilePolicy {
        max_compressed_bytes: 16,
        ..HostileFilePolicy::default()
    };
    let error = inspect_hostile_upload_with_clamav_cancel(
        &bytes,
        "too-big.docx",
        &policy,
        &CancelSignal::new(),
    )
    .expect_err("existing upload limit must refuse an oversize package");
    assert_eq!(error, UploadError::TooLarge { max: 16 });
}
