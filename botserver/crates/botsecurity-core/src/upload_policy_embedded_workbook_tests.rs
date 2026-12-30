//! #4684 — Drive OOXML uploads accept recursively validated inert embedded
//! workbooks (chart data) while keeping macros, bombs, unsafe links and
//! non-workbook nested objects refused.

use super::*;
use std::io::{Cursor, Write};

const SHEET_MIME: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
const SLIDES_MIME: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation";

fn zip_with(entries: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, body) in entries {
        let options = zip::write::FileOptions::<()>::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer
            .start_file(*name, options)
            .expect("test zip entry must start");
        writer.write_all(body).expect("test zip entry must write");
    }
    writer.finish().expect("test zip must finish").into_inner()
}

fn policy_without_scanner() -> HostileFilePolicy {
    HostileFilePolicy {
        require_malware_scanner: false,
        ..HostileFilePolicy::default()
    }
}

fn validate_drive(
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> Result<ValidatedUpload, UploadError> {
    validate_upload_with_policy(
        UploadClass::Drive,
        name,
        mime,
        bytes,
        &policy_without_scanner(),
    )
}

fn embedded_workbook(extra: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let mut entries: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", b"<Types/>".to_vec()),
        ("xl/workbook.xml", b"<workbook/>".to_vec()),
        ("xl/worksheets/sheet1.xml", b"<worksheet/>".to_vec()),
    ];
    entries.extend(extra.iter().map(|(name, bytes)| (*name, bytes.clone())));
    zip_with(&entries)
}

fn xlsx_with_embedded(name: &str, embedded: Vec<u8>) -> Vec<u8> {
    zip_with(&[
        ("[Content_Types].xml", b"<Types/>".to_vec()),
        ("xl/workbook.xml", b"<workbook/>".to_vec()),
        (name, embedded),
    ])
}

fn pptx_with_embedded(name: &str, embedded: Vec<u8>) -> Vec<u8> {
    zip_with(&[
        ("[Content_Types].xml", b"<Types/>".to_vec()),
        ("ppt/presentation.xml", b"<p:presentation/>".to_vec()),
        (name, embedded),
    ])
}

#[test]
fn drive_accepts_valid_embedded_workbooks_in_xlsx_and_pptx() {
    let workbook = embedded_workbook(&[
        (
            "xl/externalLinks/externalLink1.xml",
            b"<externalLink/>".to_vec(),
        ),
        (
            "xl/externalLinks/_rels/externalLink1.xml.rels",
            br#"<Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/externalLinkPath" Target="https://example.com/source.xlsx" TargetMode="External"/></Relationships>"#.to_vec(),
        ),
    ]);
    let xlsx = xlsx_with_embedded(
        "xl/embeddings/Microsoft_Excel_Worksheet1.xlsx",
        workbook.clone(),
    );
    let upload = validate_drive("chart.xlsx", SHEET_MIME, &xlsx)
        .expect("Drive accepts an XLSX with a validated embedded workbook");
    assert_eq!(upload.extension, "xlsx");

    let pptx = pptx_with_embedded(
        "ppt/embeddings/Microsoft_Excel_Worksheet1.xlsx",
        workbook,
    );
    let upload = validate_drive("deck.pptx", SLIDES_MIME, &pptx)
        .expect("Drive accepts a PPTX with a validated embedded workbook");
    assert_eq!(upload.extension, "pptx");
}

#[test]
fn drive_refuses_macro_vba_inside_an_embedded_workbook() {
    let compromised = embedded_workbook(&[("xl/vbaProject.bin", vec![0x01, 0x02, 0x03])]);
    let xlsx = xlsx_with_embedded(
        "xl/embeddings/Microsoft_Excel_Worksheet1.xlsx",
        compromised,
    );
    let error = validate_drive("chart.xlsx", SHEET_MIME, &xlsx)
        .expect_err("embedded VBA must stay refused");
    assert!(matches!(error, UploadError::ArchiveMacro { .. }), "{error:?}");
}

#[test]
fn drive_refuses_a_zip_bomb_inside_an_embedded_workbook() {
    let mut block = Vec::with_capacity(1024);
    for index in 0..1024u32 {
        block.push(((index.wrapping_mul(37) ^ (index >> 3)) & 0xff) as u8);
    }
    let mut payload = Vec::with_capacity(64 * 1024);
    for _ in 0..64 {
        payload.extend_from_slice(&block);
    }
    let bomb = embedded_workbook(&[("xl/worksheets/sheet1.xml", payload)]);
    let xlsx = xlsx_with_embedded("xl/embeddings/chartdata.xlsx", bomb);
    let policy = HostileFilePolicy {
        require_malware_scanner: false,
        max_uncompressed_bytes: 8 * 1024,
        ..HostileFilePolicy::default()
    };
    let error = validate_upload_with_policy(
        UploadClass::Drive,
        "bomb.xlsx",
        SHEET_MIME,
        &xlsx,
        &policy,
    )
    .expect_err("an embedded decompression bomb must be refused");
    assert!(
        matches!(
            error,
            UploadError::ArchiveUnsafe { .. } | UploadError::ArchiveCompressionRatio { .. }
        ),
        "{error:?}"
    );
}

#[test]
fn drive_refuses_oversize_and_unsafe_embedded_objects() {
    let too_large = embedded_workbook(&[("xl/sharedStrings.xml", vec![b'a'; 32 * 1024])]);
    let outer = xlsx_with_embedded("xl/embeddings/chartdata.xlsx", too_large);
    let policy = HostileFilePolicy {
        require_malware_scanner: false,
        max_uncompressed_bytes: 4 * 1024,
        ..HostileFilePolicy::default()
    };
    let error = validate_upload_with_policy(
        UploadClass::Drive,
        "oversize.xlsx",
        SHEET_MIME,
        &outer,
        &policy,
    )
    .expect_err("an embedded workbook over the size cap must be refused");
    assert!(
        matches!(
            error,
            UploadError::ArchiveUnsafe { .. } | UploadError::ArchiveCompressionRatio { .. }
        ),
        "{error:?}"
    );

    let non_zip = xlsx_with_embedded(
        "xl/embeddings/chartdata.xlsx",
        b"not a zip workbook".to_vec(),
    );
    let error = validate_drive("invalid.xlsx", SHEET_MIME, &non_zip)
        .expect_err("a non-zip part with an .xlsx embedded name must be refused");
    assert!(matches!(error, UploadError::ArchiveUnsafe { .. }), "{error:?}");

    let inner_zip = zip_with(&[("inner.txt", b"inner".to_vec())]);
    let nested_zip = xlsx_with_embedded("xl/embeddings/chartdata.zip", inner_zip);
    let error = validate_drive("nested.xlsx", SHEET_MIME, &nested_zip)
        .expect_err("an arbitrary embedded archive must stay refused");
    assert!(matches!(error, UploadError::ArchiveNested { .. }), "{error:?}");

    let loopback_inner = embedded_workbook(&[(
        "xl/_rels/workbook.xml.rels",
        br#"<Relationships><Relationship Id="rId1" Target="http://127.0.0.1/secret"/></Relationships>"#.to_vec(),
    )]);
    let loopback = xlsx_with_embedded("xl/embeddings/chartdata.xlsx", loopback_inner);
    let error = validate_drive("ssrf.xlsx", SHEET_MIME, &loopback)
        .expect_err("an embedded workbook with an internal relationship must be refused");
    assert!(
        matches!(error, UploadError::RelationshipTargetUnsafe { .. }),
        "{error:?}"
    );
}
