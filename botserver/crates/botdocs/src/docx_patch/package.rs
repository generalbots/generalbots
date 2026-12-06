//! Reading and rewriting the OPC package around the patched document part
//! (#3263). Every part except `word/document.xml` is copied byte for byte, so
//! styles, numbering, media, headers and relationships are untouched.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{DOCUMENT_PART, DocxPatchError};

pub(super) fn read_document_part(original: &[u8]) -> Result<String, DocxPatchError> {
    let mut archive = ZipArchive::new(Cursor::new(original))
        .map_err(|error| DocxPatchError::UnreadableArchive(format!("open archive: {error}")))?;
    let mut entry = archive.by_name(DOCUMENT_PART).map_err(|error| {
        DocxPatchError::MissingDocumentPart(format!("{DOCUMENT_PART}: {error}"))
    })?;
    let mut xml = String::new();
    entry.read_to_string(&mut xml).map_err(|error| {
        DocxPatchError::UnreadableArchive(format!("read {DOCUMENT_PART}: {error}"))
    })?;
    Ok(xml)
}

pub(super) fn rewrite_package(
    original: &[u8],
    patched_xml: &str,
) -> Result<Vec<u8>, DocxPatchError> {
    let archive = ZipArchive::new(Cursor::new(original))
        .map_err(|error| DocxPatchError::UnreadableArchive(format!("open archive: {error}")))?;
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    rewrite_entries(archive, &mut writer, options, patched_xml)?;
    let cursor = writer
        .finish()
        .map_err(|error| DocxPatchError::UnreadableArchive(format!("finish archive: {error}")))?;
    Ok(cursor.into_inner())
}

fn rewrite_entries(
    mut archive: ZipArchive<Cursor<&[u8]>>,
    writer: &mut ZipWriter<Cursor<Vec<u8>>>,
    options: SimpleFileOptions,
    patched_xml: &str,
) -> Result<(), DocxPatchError> {
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| DocxPatchError::UnreadableArchive(format!("read entry: {error}")))?;
        let name = entry
            .name()
            .map_err(|error| DocxPatchError::UnreadableArchive(format!("entry name: {error}")))?
            .to_string();
        writer.start_file(&name, options).map_err(|error| {
            DocxPatchError::UnreadableArchive(format!("start {name}: {error}"))
        })?;
        if name == DOCUMENT_PART {
            writer.write_all(patched_xml.as_bytes()).map_err(|error| {
                DocxPatchError::UnreadableArchive(format!("write {name}: {error}"))
            })?;
            continue;
        }
        let mut buffer = Vec::new();
        entry
            .read_to_end(&mut buffer)
            .map_err(|error| DocxPatchError::UnreadableArchive(format!("read {name}: {error}")))?;
        writer
            .write_all(&buffer)
            .map_err(|error| DocxPatchError::UnreadableArchive(format!("write {name}: {error}")))?;
    }
    Ok(())
}
