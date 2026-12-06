//! #3266 — the DOCX package store must not re-pack the container.
//!
//! The values below fail under the old writer (which wrote every entry with
//! `SimpleFileOptions::default().compression_method(Deflated)`): the stored
//! media part would be re-deflated, every timestamp would move to the save
//! moment, the unix mode and the archive comment would be dropped, and the raw
//! local-file-header bytes would no longer match the source.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

const DOCUMENT: &str = "word/document.xml";
const STORED_MEDIA: &str = "word/media/relatórios/日本語.png";
const MEDIA_DIR: &str = "word/media/relatórios/";
const COMMENT: &str = "general-bots container comment #3266";

fn unusual_mtime() -> DateTime {
    DateTime::from_date_and_time(1993, 5, 17, 9, 41, 23).expect("a valid zip timestamp")
}

fn document_xml() -> String {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">"#,
        r#"<w:body>"#,
        r#"<w:p><w:r><w:t>Intro</w:t></w:r></w:p>"#,
        r#"<w:p><w:r><w:t>Outro</w:t></w:r></w:p>"#,
        r#"<w:sectPr/></w:body></w:document>"#
    )
    .to_string()
}

/// A package with a stored (method 0) media part, an odd modification time, a
/// directory entry, non-ASCII names and an archive comment.
fn crafted_package() -> Vec<u8> {
    let mtime = unusual_mtime();
    let deflated = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .last_modified_time(mtime);
    let stored = SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(mtime)
        .unix_permissions(0o100644);

    let mut buffer = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buffer);
        for (name, data) in [
            ("[Content_Types].xml", "<Types/>"),
            ("word/styles.xml", "<w:styles/>"),
            ("word/document.xml", &document_xml()),
        ] {
            zip.start_file(name, deflated).expect("deflated entry");
            zip.write_all(data.as_bytes()).expect("write entry");
        }

        zip.add_directory(
            MEDIA_DIR,
            SimpleFileOptions::default()
                .last_modified_time(mtime)
                .unix_permissions(0o40755),
        )
        .expect("directory entry");

        // Stored, so any re-deflate moves the compression method and the
        // compressed size — a container-level change, not just a content one.
        zip.start_file(STORED_MEDIA, stored).expect("stored entry");
        zip.write_all(b"\x89PNG\r\n\x1a\n\x00\x01binary-payload")
            .expect("write media");

        zip.set_raw_comment(COMMENT.as_bytes().to_vec().into_boxed_slice())
            .expect("comment");
        zip.finish().expect("finish");
    }
    buffer.into_inner()
}

fn names(bytes: &[u8]) -> Vec<String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    (0..archive.len())
        .map(|index| {
            archive
                .by_index(index)
                .expect("entry")
                .name()
                .expect("name")
                .to_string()
        })
        .collect()
}

/// The raw local-file-header plus compressed payload of one entry, exactly as
/// stored in the container.
fn raw_entry(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let entry = archive.by_name(name).expect("entry");
    let start = entry.header_start() as usize;
    let data_start = entry.data_start().expect("data offset") as usize;
    let end = data_start + entry.compressed_size() as usize;
    bytes[start..end].to_vec()
}

fn entry_metadata(bytes: &[u8], name: &str) -> (CompressionMethod, Option<DateTime>, Option<u32>) {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let entry = archive.by_name(name).expect("entry");
    (
        entry.compression(),
        entry.last_modified(),
        entry.unix_mode(),
    )
}

fn archive_comment(bytes: &[u8]) -> Vec<u8> {
    let archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    archive.comment().to_vec()
}

/// The document store path: one edited paragraph must leave every other part
/// with the very same container bytes.
#[test]
fn docx_save_keeps_untouched_entries_raw() {
    let original = crafted_package();
    let model = vec!["Intro".to_string(), "Outro edited".to_string()];
    let outcome = crate::docx_patch::patch_docx(&original, &model).expect("patch");
    let merged = outcome.bytes.expect("an edited document must patch");

    assert_eq!(names(&original), names(&merged), "entry order must not change");
    for name in names(&original) {
        if name == DOCUMENT {
            continue;
        }
        assert_eq!(
            raw_entry(&original, &name),
            raw_entry(&merged, &name),
            "{name} must keep its raw local-file-header and payload bytes"
        );
        assert_eq!(
            entry_metadata(&original, &name),
            entry_metadata(&merged, &name),
            "{name} must keep its compression method, timestamp and unix mode"
        );
    }

    assert_eq!(
        archive_comment(&merged),
        COMMENT.as_bytes(),
        "the archive comment must survive the save"
    );
    assert_eq!(
        entry_metadata(&merged, STORED_MEDIA),
        (
            CompressionMethod::Stored,
            Some(unusual_mtime()),
            Some(0o100644)
        ),
        "a stored part must never be re-deflated by an unrelated edit"
    );

    assert_ne!(
        raw_entry(&original, DOCUMENT),
        raw_entry(&merged, DOCUMENT),
        "the edited part must be re-emitted"
    );
    assert_eq!(
        entry_metadata(&original, DOCUMENT),
        entry_metadata(&merged, DOCUMENT),
        "the edited part keeps its method, timestamp and mode"
    );
    assert!(
        String::from_utf8_lossy(&raw_entry_data(&merged, DOCUMENT)).contains("Outro edited"),
        "the edit must land in word/document.xml"
    );
}

/// The math injection writer uses the same rewriter: the equation part changes
/// and the rest of the package stays raw.
#[test]
fn math_injection_keeps_untouched_entries_raw() {
    let original = crafted_package();
    let blocks = vec![crate::math_omml::MathBlock::from_omml(
        "<m:r><m:t>x</m:t></m:r>",
        crate::math_omml::MathKind::Inline,
    )];
    let merged = crate::math_docx::inject_math_into_docx(&original, &blocks).expect("inject");

    for name in names(&original) {
        if name == DOCUMENT {
            continue;
        }
        assert_eq!(
            raw_entry(&original, &name),
            raw_entry(&merged, &name),
            "{name} must keep its raw bytes through math injection"
        );
    }
    assert_eq!(archive_comment(&merged), COMMENT.as_bytes());
}

fn raw_entry_data(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut entry = archive.by_name(name).expect("entry");
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut data).expect("read");
    data
}
