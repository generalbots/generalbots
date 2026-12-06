//! #3266 — a save must not re-pack the container.
//!
//! The values below are chosen to fail under the old `write_zip` (which wrote
//! every entry with `SimpleFileOptions::default()`): the stored entry would be
//! re-deflated, every timestamp would move to the save moment, the unix mode
//! and the archive comment would be dropped, and the raw local-file-header
//! bytes would no longer match the source.

use std::io::{Cursor, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use super::xlsx_zip_preserve::write_package;

const SHEET: &str = "xl/worksheets/sheet1.xml";
const STORED_MEDIA: &str = "xl/media/relatórios/日本語.png";
const MEDIA_DIR: &str = "xl/media/relatórios/";
const COMMENT: &str = "general-bots container comment #3266";

fn unusual_mtime() -> DateTime {
    DateTime::from_date_and_time(1993, 5, 17, 9, 41, 23).expect("a valid zip timestamp")
}

fn package_workbook() -> &'static str {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
        r#"<sheets><sheet name="Report" sheetId="1" r:id="rId1"/></sheets></workbook>"#
    )
}

fn package_rels() -> &'static str {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>"#,
        r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/sharedStrings" Target="sharedStrings.xml"/>"#,
        r#"</Relationships>"#
    )
}

fn package_sheet() -> &'static str {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        r#"<sheetData><row r="1"><c r="A1" t="s"><v>0</v></c></row>"#,
        r#"<row r="2"><c r="B2"><v>1</v></c></row></sheetData></worksheet>"#
    )
}

fn package_content_types() -> &'static str {
    concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        r#"<Override PartName="/xl/worksheets/sheet1.xml" "#,
        r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#,
        r#"</Types>"#
    )
}

/// A package with a stored (method 0) binary part, an odd modification time, a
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
            ("[Content_Types].xml", package_content_types().as_bytes()),
            ("_rels/.rels", br#"<Relationships/>"#),
            ("xl/workbook.xml", package_workbook().as_bytes()),
            ("xl/_rels/workbook.xml.rels", package_rels().as_bytes()),
            (
                "xl/sharedStrings.xml",
                br#"<sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>Item</t></si></sst>"#,
            ),
            ("xl/theme/theme1.xml", br#"<a:theme/>"#),
        ] {
            zip.start_file(name, deflated).expect("deflated entry");
            zip.write_all(data).expect("write entry");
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

        zip.start_file(SHEET, stored).expect("stored worksheet");
        zip.write_all(package_sheet().as_bytes())
            .expect("write worksheet");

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
/// stored in the container. Comparing decompressed content would miss a
/// re-deflate, a reset timestamp or a dropped unix mode.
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

/// The edit the model applies: `B2` goes from `1` to `42`.
fn edited_sheet() -> Vec<u8> {
    package_sheet()
        .replace(r#"<c r="B2"><v>1</v></c>"#, r#"<c r="B2"><v>42</v></c>"#)
        .into_bytes()
}

/// Rewrites the package the way an edit save does: only `sheet1.xml` changes,
/// so every other entry must come back as the very same container bytes.
#[test]
fn untouched_entries_keep_their_raw_container_bytes() {
    let original = crafted_package();
    let mut entries = super::xlsx_zip_preserve::read_entries(&original).expect("read package");
    let sheet = entries
        .iter_mut()
        .find(|(name, _)| name == SHEET)
        .expect("worksheet part");
    sheet.1 = edited_sheet();

    let merged = write_package(&original, &entries).expect("write package");

    let before = names(&original);
    let after = names(&merged);
    assert_eq!(before, after, "entry order must not change");

    for name in &before {
        if name == SHEET {
            continue;
        }
        assert_eq!(
            raw_entry(&original, name),
            raw_entry(&merged, name),
            "{name} must keep its raw local-file-header and payload bytes"
        );
        assert_eq!(
            entry_metadata(&original, name),
            entry_metadata(&merged, name),
            "{name} must keep its compression method, timestamp and unix mode"
        );
    }

    let archive = ZipArchive::new(Cursor::new(merged.clone())).expect("zip");
    assert_eq!(
        archive.comment(),
        COMMENT.as_bytes(),
        "the archive comment must survive the save"
    );
    drop(archive);

    assert_eq!(
        entry_metadata(&original, STORED_MEDIA),
        (
            CompressionMethod::Stored,
            Some(unusual_mtime()),
            Some(0o100644)
        ),
        "the stored entry keeps method 0, its timestamp and its mode"
    );
    assert_eq!(
        entry_metadata(&merged, STORED_MEDIA),
        entry_metadata(&original, STORED_MEDIA),
        "a stored part must never be re-deflated by an unrelated edit"
    );
}

/// The edited part keeps the source entry's container metadata even though its
/// payload is re-emitted.
#[test]
fn rewritten_entry_keeps_method_timestamp_and_mode() {
    let original = crafted_package();
    let mut entries = super::xlsx_zip_preserve::read_entries(&original).expect("read package");
    let sheet = entries
        .iter_mut()
        .find(|(name, _)| name == SHEET)
        .expect("worksheet part");
    sheet.1 = edited_sheet();

    let merged = write_package(&original, &entries).expect("write package");

    assert_ne!(
        raw_entry(&original, SHEET),
        raw_entry(&merged, SHEET),
        "the edited part must be re-emitted"
    );
    assert_eq!(
        entry_metadata(&original, SHEET),
        entry_metadata(&merged, SHEET),
        "the edited part keeps its method, timestamp and mode"
    );
}

/// The xlsx save path (#2043) is the caller that matters: an edit through the
/// model keeps every rich part at container level.
#[test]
fn cell_edit_keeps_rich_parts_at_container_level() {
    let original = crafted_package();
    let mut model = crate::storage::create_new_spreadsheet("test");
    model.source_bytes = Some(original.clone());
    model.source_path = Some("drive/report.xlsx".to_string());
    model.source_bucket = Some("gbo".to_string());
    let worksheet = &mut model.worksheets[0];
    worksheet.name = "Report".to_string();
    worksheet.data.insert(
        "0,0".to_string(),
        cell(botsheet_core::engine::value::CellValue::Text(
            "Item".to_string(),
        )),
    );
    worksheet.data.insert(
        "1,1".to_string(),
        cell(botsheet_core::engine::value::CellValue::Number(42.0)),
    );

    let merged = super::xlsx_passthrough::merge_into_original(&original, &model).expect("merge");

    for name in names(&original) {
        if name == SHEET {
            continue;
        }
        assert_eq!(
            raw_entry(&original, &name),
            raw_entry(&merged, &name),
            "{name} must keep its raw bytes through an xlsx save"
        );
    }
    assert_eq!(
        entry_metadata(&merged, STORED_MEDIA).0,
        CompressionMethod::Stored,
        "a stored media part stays stored"
    );
}

fn cell(typed: botsheet_core::engine::value::CellValue) -> crate::types::CellData {
    crate::types::CellData {
        value: None,
        typed: Some(typed),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}
