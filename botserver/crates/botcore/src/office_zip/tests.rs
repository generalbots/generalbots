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
const UNKNOWN_BINARY: &str = "custom/opaque.dat";
const MEDIA_DIR: &str = "xl/media/relatórios/";
const COMMENT: &str = "general-bots container comment #3266";
const ZIP64_COMMENT: &str = "general-bots zip64 comment #3266";
const ZIP64_TIME: u16 = 0x4D2B;
const ZIP64_DATE: u16 = 0x1AB1;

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
            (
                "[Content_Types].xml",
                "<Types><Default Extension=\"xml\" ContentType=\"application/xml\"/></Types>",
            ),
            (
                "_rels/.rels",
                "<Relationships><Relationship Id=\"rId1\" Target=\"xl/workbook.xml\"/></Relationships>",
            ),
            ("xl/workbook.xml", "<workbook/>"),
            (
                "xl/_rels/workbook.xml.rels",
                "<Relationships><Relationship Id=\"rId1\" Target=\"worksheets/sheet1.xml\"/></Relationships>",
            ),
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

        zip.start_file(UNKNOWN_BINARY, stored)
            .expect("opaque binary entry");
        zip.write_all(b"\x00\xff\x01unknown-container-payload")
            .expect("write opaque binary");

        zip.start_file(EDITED, stored).expect("stored worksheet");
        zip.write_all(b"<worksheet><v>1</v></worksheet>")
            .expect("write worksheet");

        zip.set_raw_comment(COMMENT.as_bytes().to_vec().into_boxed_slice())
            .expect("comment");
        zip.finish().expect("finish");
    }
    buffer.into_inner()
}

macro_rules! put {
    ($out:expr, $($value:expr),+ $(,)?) => {
        $( $out.extend_from_slice(&($value).to_le_bytes()); )+
    };
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// A minimal ZIP64 writer for a stored-only fixture, so the test does not rely
/// on the same writer implementation that the rewrite path uses.
struct RawZip64 {
    locals: Vec<u8>,
    central: Vec<u8>,
    count: u64,
}

impl RawZip64 {
    fn new() -> Self {
        Self { locals: Vec::new(), central: Vec::new(), count: 0 }
    }

    fn add_stored(&mut self, name: &str, data: &[u8], mode: u32) {
        let offset = self.locals.len() as u64;
        let crc = crc32(data);
        let name_len = name.len() as u16;
        let size = data.len() as u64;

        let local = &mut self.locals;
        put!(
            local,
            0x0403_4b50u32, 45u16, 0x0800u16, 0u16, ZIP64_TIME, ZIP64_DATE, crc,
            0xFFFF_FFFFu32, 0xFFFF_FFFFu32, name_len, 20u16
        );
        local.extend_from_slice(name.as_bytes());
        put!(local, 0x0001u16, 16u16, size, size);
        local.extend_from_slice(data);

        let central = &mut self.central;
        put!(
            central,
            0x0201_4b50u32, 0x032Du16, 45u16, 0x0800u16, 0u16, ZIP64_TIME, ZIP64_DATE,
            crc, 0xFFFF_FFFFu32, 0xFFFF_FFFFu32, name_len, 28u16, 0u16, 0u16, 0u16,
            mode << 16, 0xFFFF_FFFFu32
        );
        central.extend_from_slice(name.as_bytes());
        put!(central, 0x0001u16, 24u16, size, size, offset);
        self.count += 1;
    }

    fn finish(mut self, comment: &str) -> Vec<u8> {
        let cd_offset = self.locals.len() as u64;
        let cd_size = self.central.len() as u64;
        self.locals.extend_from_slice(&self.central);
        let zip64_offset = self.locals.len() as u64;
        let out = &mut self.locals;
        put!(
            out,
            0x0606_4b50u32, 44u64, 0x032Du16, 45u16, 0u32, 0u32, self.count, self.count,
            cd_size, cd_offset, 0x0706_4b50u32, 0u32, zip64_offset, 1u32,
            0x0605_4b50u32, 0u16, 0u16, 0xFFFFu16, 0xFFFFu16, 0xFFFF_FFFFu32,
            0xFFFF_FFFFu32, comment.len() as u16
        );
        out.extend_from_slice(comment.as_bytes());
        self.locals
    }
}

fn zip64_package() -> Vec<u8> {
    let mut zip = RawZip64::new();
    zip.add_stored("[Content_Types].xml", b"<Types/>", 0o100644);
    zip.add_stored(
        STORED_MEDIA,
        b"\x89PNG\r\n\x1a\n\x00\x02zip64-payload",
        0o100644,
    );
    zip.add_stored("xl/theme/theme1.xml", b"<a:theme/>", 0o100644);
    zip.add_stored(EDITED, b"<worksheet><v>1</v></worksheet>", 0o100644);
    zip.finish(ZIP64_COMMENT)
}

fn compressed_payload(bytes: &[u8], name: &str) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(bytes.to_vec())).expect("zip");
    let entry = archive.by_name(name).expect("entry");
    let start = entry.data_start().expect("data offset") as usize;
    let end = start + entry.compressed_size() as usize;
    bytes[start..end].to_vec()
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
    for name in [
        "[Content_Types].xml",
        "_rels/.rels",
        "xl/_rels/workbook.xml.rels",
    ] {
        assert_eq!(
            text_of(&merged, name),
            text_of(&original, name),
            "package graph entry changed: {name}"
        );
    }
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
    assert_eq!(
        read_part_bytes(&merged, UNKNOWN_BINARY)
            .expect("read opaque binary")
            .as_deref(),
        Some(&b"\x00\xff\x01unknown-container-payload"[..]),
        "an unknown binary part must reopen unchanged"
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
fn no_op_replacements_and_write_package_keep_the_original_bytes() {
    let original = crafted_package();
    let same = rewrite_package(&original, &[EDITED], |_, content| Ok(Some(content.to_vec())))
        .expect("rewrite");
    assert_eq!(same, original, "an identical replacement must not repack");

    let entries = read_entries(&original).expect("read package");
    let written = write_package(&original, &entries).expect("write package");
    assert_eq!(written, original, "an unchanged list must return the original");

    let content = read_part_bytes(&original, EDITED).expect("read").expect("part");
    let mut edits = PackageEdits::new();
    edits.put(EDITED, content);
    edits.remove("xl/does-not-exist.xml");
    edits.put("xl/does-not-exist.xml", b"ignored".to_vec());
    let merged = rewrite_package_editing(&original, &edits).expect("edits");
    assert_eq!(merged, original, "no-op edits must not rebuild the archive");
}

#[test]
fn zip64_archive_keeps_untouched_members_metadata_order_and_comment() {
    let original = zip64_package();
    assert!(
        original.windows(4).any(|window| window == b"PK\x06\x06".as_slice()),
        "the fixture must carry a ZIP64 end record"
    );
    let names = part_names(&original).expect("names");
    let expected = ["[Content_Types].xml", STORED_MEDIA, "xl/theme/theme1.xml", EDITED];
    assert_eq!(names, expected.map(|name| name.to_string()).to_vec());
    let merged = rewrite_package(&original, &[EDITED], |_, _| {
        Ok(Some(b"<worksheet><v>99</v></worksheet>".to_vec()))
    })
    .expect("rewrite zip64 package");

    assert_eq!(part_names(&merged).expect("names"), names, "order must not change");
    for name in names.iter().filter(|name| name.as_str() != EDITED) {
        assert_eq!(compressed_payload(&original, name), compressed_payload(&merged, name));
        assert_eq!(metadata(&original, name), metadata(&merged, name));
    }
    assert_eq!(text_of(&merged, "xl/theme/theme1.xml"), "<a:theme/>");
    assert_eq!(
        read_part_bytes(&merged, STORED_MEDIA).expect("read media").as_deref(),
        Some(&b"\x89PNG\r\n\x1a\n\x00\x02zip64-payload"[..]),
        "the untouched stored media must reopen byte-identically"
    );
    assert_eq!(metadata(&original, EDITED), metadata(&merged, EDITED));
    assert_eq!(text_of(&merged, EDITED), "<worksheet><v>99</v></worksheet>");
    assert_eq!(comment(&merged), ZIP64_COMMENT.as_bytes());
}

#[test]
fn write_package_appends_new_entries_in_caller_order() {
    let original = crafted_package();
    let mut entries = read_entries(&original).expect("read package");
    entries.push(("xl/worksheets/sheet2.xml".to_string(), b"<worksheet/>".to_vec()));
    entries.push(("customXml/item1.xml".to_string(), b"<root/>".to_vec()));
    let merged = write_package(&original, &entries).expect("write package");

    let names = part_names(&merged).expect("names");
    let tail: Vec<&str> = names[names.len() - 2..].iter().map(String::as_str).collect();
    assert_eq!(tail, vec!["xl/worksheets/sheet2.xml", "customXml/item1.xml"]);
    for name in part_names(&original).expect("names") {
        assert_eq!(raw_entry(&original, &name), raw_entry(&merged, &name));
    }
}

#[test]
fn malformed_archives_are_refused_without_panicking() {
    let garbage = b"PK\x03\x04not a complete archive";
    assert!(read_entries(garbage).is_err());
    assert!(read_part_bytes(garbage, EDITED).is_err());
    let mut edits = PackageEdits::new();
    edits.put(EDITED, b"<worksheet/>".to_vec());
    assert!(rewrite_package_editing(garbage, &edits).is_err());
    assert!(write_package(garbage, &[]).is_err());
    assert!(rewrite_package(garbage, &[EDITED], |_, _| Ok(Some(b"x".to_vec()))).is_err());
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
