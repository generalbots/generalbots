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
