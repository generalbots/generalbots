//! #3102 — layout parsing for the knowledge-base ingestion path and for
//! Drive search.
//!
//! A scan or a photo of a receipt has no text layer, so the ordinary text
//! extraction produced nothing: the file was marked indexed with zero chunks
//! (a scanned PDF) or rejected as an unsupported format (an image), and a
//! phrase that exists only inside the scan could never be found again. The
//! layout parser (#3091) reads the same bytes, asks the OCR engine for the
//! pages that need it and answers with blocks, tables and a flattened
//! `searchable_text`.
//!
//! Two callers use it:
//!
//! * [`index_scanned_layout`] writes that text into a sidecar document and
//!   indexes it under the real Drive key, so the knowledge base carries the
//!   scan's content;
//! * [`layout_search_text`] hands Drive search the same text so a scan-only
//!   phrase is a hit.
//!
//! A failure is a warning, never an abort: the caller keeps its own flow and
//! no chat session is blocked by a file the parser cannot read.

#[cfg(any(feature = "research", feature = "llm"))]
use botcore::kb::{IndexingResult, KnowledgeBaseManager};
#[cfg(any(feature = "research", feature = "llm"))]
use uuid::Uuid;
use botvision::layout::{
    self, DocumentLayout, LayoutError, LayoutSource, MissingEngine, ParseOptions, ReqwestOcrEngine,
};

/// Extensions the plain extractor cannot read and the layout parser can: a
/// scanned PDF carries no text layer and a receipt photo is an image.
const LAYOUT_EXTENSIONS: &[&str] = &[
    "pdf", "png", "apng", "jpg", "jpeg", "tif", "tiff", "bmp", "webp", "gif",
];

/// Upper bound for one layout parse inside the knowledge-base path. The
/// caller already applies the same budget to the ordinary extraction.
const PARSE_TIMEOUT_SECS: u64 = 180;

/// True when the layout parser is worth a call for this file name.
pub(crate) fn is_layout_candidate(file_name: &str) -> bool {
    let lower = file_name.to_ascii_lowercase();
    let Some((_, extension)) = lower.rsplit_once('.') else {
        return false;
    };
    LAYOUT_EXTENSIONS.contains(&extension)
}

/// Media type handed to the OCR engine. The parser still decides from the
/// magic bytes; this only keeps a mislabelled payload from reaching the
/// engine as the wrong kind.
fn guess_mime_type(file_name: &str) -> String {
    let lower = file_name.to_ascii_lowercase();
    let extension = lower.rsplit_once('.').map(|(_, ext)| ext).unwrap_or("");
    match extension {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "tif" | "tiff" => "image/tiff",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// The registered engine, or the placeholder that reports "not configured".
fn layout_engine() -> Box<dyn botvision::LayoutOcrEngine> {
    match ReqwestOcrEngine::from_stack() {
        Some(engine) => Box::new(engine),
        None => Box::new(MissingEngine),
    }
}

/// Parses one payload. The caller owns the failure: a corrupt or encrypted
/// file answers with a sanitized reason instead of an exception.
async fn parse_layout(data: &[u8], file_name: &str) -> Result<DocumentLayout, LayoutError> {
    let source = LayoutSource::new(data.to_vec(), file_name, guess_mime_type(file_name));
    let engine = layout_engine();
    let options = ParseOptions::default();
    layout::parse_document(&source, &options, engine.as_ref(), None).await
}

/// Deterministic one-line summary of a parsed layout, used in logs.
#[cfg(any(feature = "research", feature = "llm"))]
fn summarize(layout: &DocumentLayout) -> String {
    let blocks = layout.blocks().count();
    let tables = layout.tables().len();
    let failed = layout
        .pages
        .iter()
        .filter(|page| page.status == botvision::PageStatus::Failed)
        .count();
    format!(
        "{} pages, {} blocks, {} tables, {} failed pages",
        layout.page_count, blocks, tables, failed
    )
}

/// Flattened text of a document, or `None` when there is nothing to search.
/// A failure is logged server-side and answered as "no match", so a scan the
/// engine cannot read never aborts a Drive search.
pub(crate) async fn layout_search_text(data: &[u8], file_name: &str) -> Option<String> {
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(PARSE_TIMEOUT_SECS),
        parse_layout(data, file_name),
    )
    .await;
    match outcome {
        Ok(Ok(layout)) => {
            let text = layout.searchable_text.trim().to_string();
            if text.is_empty() {
                None
            } else {
                Some(text)
            }
        }
        Ok(Err(error)) => {
            log::debug!(
                "layout parse of {file_name} produced no text: {}",
                error.message()
            );
            None
        }
        Err(_) => {
            log::warn!("layout parse of {file_name} timed out; no text indexed");
            None
        }
    }
}

/// Indexes a scan or a photo through the layout parser (#3102).
///
/// The flattened text is written to a sidecar document and indexed under the
/// real Drive key, so the points are replaced on the next upload of the same
/// object instead of accumulating. Answers with the indexing result, or
/// `None` when the document produced no searchable text.
#[cfg(any(feature = "research", feature = "llm"))]
pub(crate) async fn index_scanned_layout(
    kb_manager: &KnowledgeBaseManager,
    bot_id: Uuid,
    bot_name: &str,
    kb_name: &str,
    file_name: &str,
    data: &[u8],
    document_id: Option<&str>,
) -> Option<IndexingResult> {
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(PARSE_TIMEOUT_SECS),
        parse_layout(data, file_name),
    )
    .await;
    let layout = match outcome {
        Ok(Ok(layout)) => layout,
        Ok(Err(error)) => {
            log::warn!(
                "layout parse of {file_name} for bot {bot_name} failed: {}",
                error.message()
            );
            return None;
        }
        Err(_) => {
            log::warn!("layout parse of {file_name} for bot {bot_name} timed out");
            return None;
        }
    };

    let text = layout.searchable_text.trim();
    if text.is_empty() {
        log::info!(
            "layout parse of {file_name} for bot {bot_name} found no searchable text ({})",
            summarize(&layout)
        );
        return None;
    }

    let sidecar = match write_sidecar(file_name, text) {
        Some(path) => path,
        None => return None,
    };
    let indexed = kb_manager
        .index_single_file_with_id(bot_id, bot_name, kb_name, &sidecar, document_id)
        .await;
    if let Err(error) = std::fs::remove_file(&sidecar) {
        log::debug!(
            "temporary layout sidecar {} not removed: {error}",
            sidecar.display()
        );
    }

    match indexed {
        Ok(result) => {
            log::info!(
                "Layout parse indexed {} chunks from {file_name} into {} for bot {} ({})",
                result.chunks_indexed,
                result.collection_name,
                bot_name,
                summarize(&layout)
            );
            Some(result)
        }
        Err(error) => {
            log::warn!(
                "layout text of {file_name} could not be indexed for bot {bot_name}: {error}"
            );
            None
        }
    }
}

/// Writes the flattened text to a `.txt` sidecar next to the temp directory.
/// The extension is what makes the indexer read it as text; the stem keeps
/// the original file name so a search result still points at the scan.
#[cfg(any(feature = "research", feature = "llm"))]
fn write_sidecar(file_name: &str, text: &str) -> Option<std::path::PathBuf> {
    let stem = std::path::Path::new(file_name)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("scan");
    let path = std::env::temp_dir().join(format!(
        "gb_layout_{}_{stem}.layout.txt",
        uuid::Uuid::new_v4()
    ));
    match std::fs::write(&path, text) {
        Ok(()) => Some(path),
        Err(error) => {
            log::error!(
                "layout sidecar {} could not be written: {error}",
                path.display()
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The knowledge-base path only calls the parser for the formats it can
    /// read; everything else keeps the ordinary extractor.
    #[test]
    fn only_scan_and_photo_extensions_are_candidates() {
        for name in [
            "receipt.pdf",
            "photo.PNG",
            "IMG_1234.jpeg",
            "page.tif",
            "board.bmp",
            "diagram.webp",
        ] {
            assert!(is_layout_candidate(name), "{name} should be a candidate");
        }
        for name in [
            "manual.docx",
            "data.csv",
            "notes.md",
            "no-extension",
            "a.txt",
        ] {
            assert!(!is_layout_candidate(name), "{name} must not be a candidate");
        }
    }

    #[test]
    fn the_mime_type_follows_the_extension_and_defaults_safely() {
        assert_eq!(guess_mime_type("a.pdf"), "application/pdf");
        assert_eq!(guess_mime_type("A.JPG"), "image/jpeg");
        assert_eq!(guess_mime_type("a.tiff"), "image/tiff");
        assert_eq!(guess_mime_type("a.zip"), "application/octet-stream");
    }

    /// A payload that is not a document never becomes a scan: the parser
    /// refuses it and Drive search answers "no match" instead of an error.
    #[tokio::test]
    async fn a_payload_that_is_not_a_document_has_no_search_text() {
        let text = layout_search_text(b"not a document at all", "note.bin").await;
        assert!(text.is_none());
    }
}
