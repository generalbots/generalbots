//! Reading and rewriting the OPC package around the patched document part
//! (#3263, #3266). Every part except `word/document.xml` is copied as raw
//! compressed data, so styles, numbering, media, headers and relationships are
//! untouched at container level too — same compressed bytes, compression
//! method, timestamps, unix modes and archive comment.

use std::io::{Cursor, Read};

use zip::ZipArchive;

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

/// Rewrites `word/document.xml` and copies every other part verbatim.
pub(super) fn rewrite_package(
    original: &[u8],
    patched_xml: &str,
) -> Result<Vec<u8>, DocxPatchError> {
    crate::package_zip::rewrite_package(original, &[DOCUMENT_PART], |name, _content| {
        if name == DOCUMENT_PART {
            Ok(Some(patched_xml.as_bytes().to_vec()))
        } else {
            Ok(None)
        }
    })
    .map_err(DocxPatchError::UnreadableArchive)
}
