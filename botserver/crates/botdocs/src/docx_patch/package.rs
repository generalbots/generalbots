//! Reading and rewriting the OPC package around the patched document part
//! (#3263, #3266). Every part except `word/document.xml` is copied as raw
//! compressed data, so styles, numbering, media, headers and relationships are
//! untouched at container level too — same compressed bytes, compression
//! method, timestamps, unix modes and archive comment.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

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

/// Reads `word/styles.xml` when present. Missing or unreadable styles are
/// non-fatal: style inheritance simply stays unresolved for that save.
pub(crate) fn read_styles_xml(original: &[u8]) -> Option<String> {
    let mut archive = ZipArchive::new(Cursor::new(original)).ok()?;
    let mut entry = archive.by_name("word/styles.xml").ok()?;
    let mut xml = String::new();
    entry.read_to_string(&mut xml).ok()?;
    Some(xml)
}

pub(super) fn read_story_parts(
    original: &[u8],
) -> Result<Vec<(String, String)>, DocxPatchError> {
    let names = botcore::office_zip::part_names(original)
        .map_err(DocxPatchError::UnreadableArchive)?;
    let mut parts = Vec::new();
    for name in names {
        if crate::docx_fidelity::story_kind_for_part(&name).is_none() {
            continue;
        }
        let bytes = botcore::office_zip::read_part_bytes(original, &name)
            .map_err(DocxPatchError::UnreadableArchive)?
            .ok_or_else(|| {
                DocxPatchError::UnreadableArchive(format!("part {name} disappeared while reading"))
            })?;
        let xml = String::from_utf8(bytes).map_err(|error| {
            DocxPatchError::UnreadableArchive(format!("read {name}: {error}"))
        })?;
        parts.push((name, xml));
    }
    Ok(parts)
}

/// Rewrites only `part`, leaving every other entry raw-copied (#3266).
pub(super) fn rewrite_story_part(
    original: &[u8],
    part: &str,
    patched_xml: &str,
) -> Result<Vec<u8>, DocxPatchError> {
    botcore::office_zip::rewrite_package(original, &[part], |name, _content| {
        if name == part {
            Ok(Some(patched_xml.as_bytes().to_vec()))
        } else {
            Ok(None)
        }
    })
    .map_err(DocxPatchError::UnreadableArchive)
}

/// #4833 — rewrite `word/document.xml` when the caller already produced the
/// changed XML. The shared helper must first inflate the old document part to
/// prove it changed; finish_patch already knows it differs, so this avoids one
/// full XML inflate on every autosave while preserving every other entry raw.
pub(super) fn rewrite_package_known(
    original: &[u8],
    patched_xml: &str,
) -> Result<Vec<u8>, DocxPatchError> {
    fn open(error: String) -> DocxPatchError {
        DocxPatchError::UnreadableArchive(error)
    }
    let mut archive =
        ZipArchive::new(Cursor::new(original)).map_err(|e| open(format!("open archive: {e}")))?;
    let comment = archive.comment().to_vec();
    let mut output = Cursor::new(Vec::new());
    let mut found = false;
    {
        let mut writer = ZipWriter::new(&mut output);
        for index in 0..archive.len() {
            let (document_target, is_document) = {
                let entry = archive
                    .by_index(index)
                    .map_err(|e| open(format!("read entry {index}: {e}")))?;
                let name = entry
                    .name()
                    .map_err(|e| open(format!("zip entry {index} name: {e}")))?
                    .to_string();
                if name == DOCUMENT_PART {
                    let mut options =
                        SimpleFileOptions::default().compression_method(entry.compression());
                    if let Some(modified) = entry.last_modified() {
                        options = options.last_modified_time(modified);
                    }
                    if let Some(mode) = entry.unix_mode() {
                        options = options.unix_permissions(mode);
                    }
                    (Some((name, options)), true)
                } else {
                    (None, false)
                }
            };
            if let (true, Some((name, options))) = (is_document, document_target) {
                found = true;
                writer
                    .start_file(&name, options)
                    .map_err(|e| open(format!("start {name}: {e}")))?;
                writer
                    .write_all(patched_xml.as_bytes())
                    .map_err(|e| open(format!("write {name}: {e}")))?;
            } else {
                let entry = archive
                    .by_index(index)
                    .map_err(|e| open(format!("read entry {index}: {e}")))?;
                writer
                    .raw_copy_file(entry)
                    .map_err(|e| open(format!("copy entry {index}: {e}")))?;
            }
        }
        writer
            .set_raw_comment(comment.into_boxed_slice())
            .map_err(|e| open(format!("comment: {e}")))?;
        writer
            .finish()
            .map_err(|e| open(format!("finish package: {e}")))?;
    }
    if !found {
        return Ok(original.to_vec());
    }
    Ok(output.into_inner())
}
