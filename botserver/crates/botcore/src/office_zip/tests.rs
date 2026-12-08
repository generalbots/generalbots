//! #3266 — the shared office-zip rewriter keeps the container it was given.
//!
//! The values below fail under a writer that re-packs every entry with
//! `SimpleFileOptions::default()`: the stored entry would be re-deflated, every
//! timestamp would move to the save moment, the unix mode and the archive
//! comment would be dropped, and the raw bytes of an untouched entry would no
//! longer match the source. Sheets and Docs assert the same contract through
//! their own save paths; this file pins it on the helper they share.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use super::{
    part_names, read_entries, read_part_bytes, read_part_text, rewrite_package,
    rewrite_package_editing, write_package, PackageEdits,
};

const EDITED: &str = "xl/worksheets/sheet1.xml";
const STORED_MEDIA: &str = "xl/media/relatórios/日本語.png";
const MEDIA_DIR: &str = "xl/media/relatórios/";
const COMMENT: &str = "general-bots container comment #3266";

fn unusual_mtime() -> DateTime {
    DateTime::from_date_and_time(1993, 5, 17, 9, 41, 23).expect("a valid zip timestamp")
}

/// A package with a stored (method 0) binary part, a directory entry, an odd
/// modification time, non-ASCII names and an archive comment.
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
            ("xl/workbook.xml", "<workbook/>"),
            ("xl/theme/theme1.xml", "<a:theme/>"),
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

        zip.start_file(STORED_MEDIA, stored).expect("stored entry");
        zip.write_all(b"\x89PNG\r\n\x1a\n\x00\x01binary-payload")
            .expect("write media");

        zip.start_file(EDITED, stored).expect("stored worksheet");
        zip.write_all(b"<worksheet><v>1</v></worksheet>")
            .expect("write worksheet");

        zip.set_raw_comment(COMMENT.as_bytes().to_vec().into_boxed_slice())
            .expect("comment");
        zip.finish().expect("finish");
    }
    buffer.into_inner()
}

/// The raw local-file-header plus compressed payload of one entry — comparing
/// decompressed content would miss a re-deflate, a reset timestamp or a
/// dropped unix mode.
fn raw_entry(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let entry = archive.by_name(name).expect("entry");
    let start = entry.header_start() as usize;
    let data_start = entry.data_start().expect("data offset") as usize;
    let end = data_start + entry.compressed_size() as usize;
    bytes[start..end].to_vec()
}

fn metadata(bytes: &[u8], name: &str) -> (CompressionMethod, Option<DateTime>, Option<u32>) {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let entry = archive.by_name(name).expect("entry");
    (
        entry.compression(),
        entry.last_modified(),
        entry.unix_mode(),
    )
}

fn comment(bytes: &[u8]) -> Vec<u8> {
    let archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    archive.comment().to_vec()
}

fn text_of(bytes: &[u8], name: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let mut entry = archive.by_name(name).expect("entry");
    let mut data = String::new();
    entry.read_to_string(&mut data).expect("read");
    data
}

#[test]
fn untouched_entries_keep_their_raw_container_bytes() {
    let original = crafted_package();
    let merged = rewrite_package(&original, &[EDITED], |_, _| {
        Ok(Some(b"<worksheet><v>42</v></worksheet>".to_vec()))
    })
    .expect("rewrite");

    let before = part_names(&original).expect("names");
    assert_eq!(
        before,
        part_names(&merged).expect("names"),
        "entry order must not change"
    );
    for name in &before {
        if name == EDITED {
            continue;
        }
        assert_eq!(
            raw_entry(&original, name),
            raw_entry(&merged, name),
            "{name} must keep its raw local-file-header and payload bytes"
        );
        assert_eq!(
            metadata(&original, name),
            metadata(&merged, name),
            "{name} must keep its compression method, timestamp and unix mode"
        );
    }

    assert_eq!(
        comment(&merged),
        COMMENT.as_bytes(),
        "the comment must survive"
    );
    assert_eq!(
        metadata(&original, STORED_MEDIA),
        (
            CompressionMethod::Stored,
            Some(unusual_mtime()),
            Some(0o100644)
        ),
        "the fixture must really hold a stored entry with an unusual timestamp"
    );
    assert_eq!(
        text_of(&merged, EDITED),
        "<worksheet><v>42</v></worksheet>",
        "the edit must land in the target part"
    );
}

#[test]
fn rewritten_entry_keeps_method_timestamp_and_mode() {
    let original = crafted_package();
    let merged = rewrite_package(&original, &["xl/workbook.xml".to_string()], |_, _| {
        Ok(Some(b"<workbook patched=\"1\"/>".to_vec()))
    })
    .expect("rewrite");

    assert_ne!(
        raw_entry(&original, "xl/workbook.xml"),
        raw_entry(&merged, "xl/workbook.xml")
    );
    assert_eq!(
        metadata(&original, "xl/workbook.xml"),
        metadata(&merged, "xl/workbook.xml"),
        "a rewritten part keeps its method, timestamp and mode"
    );
}

#[test]
fn a_save_with_no_edit_returns_the_same_bytes() {
    let original = crafted_package();
    let merged = rewrite_package_editing(&original, &PackageEdits::new()).expect("edits");
    assert_eq!(
        merged, original,
        "an empty edit list must not touch the container"
    );
}

#[test]
fn edits_drop_and_append_entries_in_order() {
    let original = crafted_package();
    let mut edits = PackageEdits::new();
    edits.put(EDITED, b"<worksheet/>".to_vec());
    edits.remove("xl/theme/theme1.xml");
    edits.add("xl/worksheets/sheet2.xml", b"<worksheet/>".to_vec());
    let merged = rewrite_package_editing(&original, &edits).expect("edits");

    let names = part_names(&merged).expect("names");
    assert!(
        !names.iter().any(|name| name == "xl/theme/theme1.xml"),
        "a removed part is gone"
    );
    assert_eq!(
        names.last().map(String::as_str),
        Some("xl/worksheets/sheet2.xml")
    );
    assert_eq!(
        raw_entry(&original, STORED_MEDIA),
        raw_entry(&merged, STORED_MEDIA)
    );
    assert_eq!(comment(&merged), COMMENT.as_bytes());
}

#[test]
fn write_package_compares_decompressed_bytes_and_keeps_the_rest_raw() {
    let original = crafted_package();
    let mut entries = read_entries(&original).expect("read package");
    let sheet = entries
        .iter_mut()
        .find(|(name, _)| name == EDITED)
        .expect("worksheet part");
    sheet.1 = b"<worksheet><v>7</v></worksheet>".to_vec();

    let merged = write_package(&original, &entries).expect("write package");

    for (name, _) in entries.iter().filter(|(name, _)| name != EDITED) {
        assert_eq!(
            raw_entry(&original, name),
            raw_entry(&merged, name),
            "{name} must keep its raw bytes"
        );
    }
    assert_eq!(metadata(&merged, EDITED), metadata(&original, EDITED));
    assert_eq!(comment(&merged), COMMENT.as_bytes());

    // A name the list does not carry any more is a deletion, not a copy.
    let kept: Vec<(String, Vec<u8>)> = entries
        .into_iter()
        .filter(|(name, _)| name != "xl/theme/theme1.xml")
        .collect();
    let dropped = write_package(&original, &kept).expect("write package");
    assert!(!part_names(&dropped)
        .expect("names")
        .iter()
        .any(|name| name == "xl/theme/theme1.xml"));
}

#[test]
fn reading_a_missing_part_reports_none() {
    let original = crafted_package();
    assert!(read_part_bytes(&original, "xl/charts/chart1.xml")
        .expect("read")
        .is_none());
    assert!(read_part_text(&original, "xl/charts/chart1.xml")
        .expect("read")
        .is_none());
    assert_eq!(
        read_part_text(&original, EDITED).expect("read").as_deref(),
        Some("<worksheet><v>1</v></worksheet>")
    );
}
