//! #3102 — layout parsing for the knowledge-base ingestion path and Drive
//! search.
//!
//! A scan or a photo of a receipt has no text layer, so the ordinary text
//! extraction produced nothing: the file was marked indexed with zero chunks
//! (a scanned PDF) or rejected as an unsupported format (an image), and a
//! phrase that exists only inside the scan could never be found again. The
//! layout parser (#3091) reads the same bytes, asks the OCR engine for the
//! pages that need it and answers with pages, headings, tables — and a
//! flattened `searchable_text`.
//!
//! Two callers use it, through one seam:
//!
//! * the knowledge-base ingestion path asks
//!   [`botcore::kb::extract_layout`], which reaches [`VisionLayoutExtractor`]
//!   because [`install_layout_extractor`] registered it at boot. Ingestion
//!   keeps the structure: headings, page markers and table rows are rendered
//!   into the chunker's line format by [`render_structured_text`], so a chunk
//!   carries its section instead of one collapsed paragraph;
//! * [`layout_hit`] hands Drive search the same parse so a scan-only phrase is
//!   a hit, plus the [`DocumentStructure`] that says *where* in the document
//!   it is (section, table, page or the whole document).
//!
//! A failure is a warning, never an abort: the caller keeps its own flow and
//! no chat session is blocked by a file the parser cannot read.

use crate::layout_structure::{render_structured_text, DocumentStructure, LayoutLocation};
use async_trait::async_trait;
use botcore::kb::{LayoutExtract, LayoutExtractor};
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

/// Upper bound for one parse inside Drive search. A search walks up to 120
/// candidates, so one slow scan must not hold the whole answer: past this
/// budget the object simply is not a body match.
const SEARCH_PARSE_TIMEOUT_SECS: u64 = 45;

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

/// Parses one payload under a time budget. `None` is "no text" — a corrupt,
/// encrypted, oversized or unreadable file — never an error the caller must
/// handle.
async fn parse_with_timeout(
    data: &[u8],
    file_name: &str,
    budget_secs: u64,
) -> Option<DocumentLayout> {
    let outcome = tokio::time::timeout(
        std::time::Duration::from_secs(budget_secs),
        parse_layout(data, file_name),
    )
    .await;
    match outcome {
        Ok(Ok(layout)) => Some(layout),
        Ok(Err(error)) => {
            log::warn!(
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

/// Ingestion budget: a single upload may take its time.
async fn parse_bounded(data: &[u8], file_name: &str) -> Option<DocumentLayout> {
    parse_with_timeout(data, file_name, PARSE_TIMEOUT_SECS).await
}

/// The layout parser as the knowledge-base ingestion seam sees it.
///
/// Registered once at boot by [`install_layout_extractor`]; the seam calls it
/// only after the ordinary extractor refused the format or produced zero
/// chunks, so a document the plain path already reads never pays for a parse.
pub struct VisionLayoutExtractor;

#[async_trait]
impl LayoutExtractor for VisionLayoutExtractor {
    fn supports(&self, file_name: &str) -> bool {
        is_layout_candidate(file_name)
    }

    async fn extract(&self, file_name: &str, data: &[u8]) -> Result<Option<LayoutExtract>, String> {
        let Some(layout) = parse_bounded(data, file_name).await else {
            return Ok(None);
        };
        let structure = DocumentStructure::from_layout(&layout);
        let extract = LayoutExtract {
            structured_text: render_structured_text(&layout),
            plain_text: layout.searchable_text.clone(),
            page_count: layout.page_count as usize,
            section_count: structure.sections().len(),
            table_count: structure.tables().len(),
            warnings: layout.warnings.clone(),
        };
        if extract.is_empty() {
            log::info!("layout parse of {file_name} produced no text to index");
            return Ok(None);
        }
        log::info!(
            "layout parse of {file_name}: {} pages, {} sections, {} tables",
            extract.page_count,
            extract.section_count,
            extract.table_count
        );
        Ok(Some(extract))
    }
}

/// Registers the layout parser with the knowledge-base ingestion seam.
///
/// Idempotent: a second call keeps the first registration. Called when the
/// Drive repository is built, which is the only host that ingests `.gbkb`
/// content; a host without Drive keeps the ordinary extractor only.
pub fn install_layout_extractor() {
    botcore::kb::register_layout_extractor(std::sync::Arc::new(VisionLayoutExtractor));
}

/// One parsed scan as Drive search needs it: the text to match, and the
/// structure that says where the phrase lives.
pub(crate) struct LayoutHit {
    pub text: String,
    pub structure: DocumentStructure,
}

/// Parses one payload for Drive search. `None` when there is no text at all.
pub(crate) async fn layout_hit(data: &[u8], file_name: &str) -> Option<LayoutHit> {
    let layout = parse_with_timeout(data, file_name, SEARCH_PARSE_TIMEOUT_SECS).await?;
    let text = layout.searchable_text.trim().to_string();
    if text.is_empty() {
        return None;
    }
    Some(LayoutHit {
        text,
        structure: DocumentStructure::from_layout(&layout),
    })
}

/// Where a query lives inside a parsed scan, or `None` when it is not there.
pub(crate) fn locate(hit: &LayoutHit, query: &str) -> Option<LayoutLocation> {
    hit.structure.locate(query)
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

    /// The extractor only answers for the formats it declared, so the seam
    /// never hands it a document it would refuse anyway.
    #[test]
    fn the_registered_extractor_declares_the_scan_formats() {
        let extractor = VisionLayoutExtractor;
        assert!(extractor.supports("scan.pdf"));
        assert!(extractor.supports("receipt.png"));
        assert!(!extractor.supports("contract.docx"));
    }

    /// A payload that is not a document never becomes a scan: the parser
    /// refuses it and Drive search answers "no match" instead of an error.
    #[tokio::test]
    async fn a_payload_that_is_not_a_document_has_no_search_text() {
        let hit = layout_hit(b"not a document at all", "note.bin").await;
        assert!(hit.is_none());
    }

    /// A refused payload is `Ok(None)` for the seam, never an error that
    /// could fail an upload.
    #[tokio::test]
    async fn a_refused_payload_is_no_content_for_ingestion() {
        let extract = VisionLayoutExtractor
            .extract("note.png", b"not a document at all")
            .await;
        assert!(matches!(extract, Ok(None)), "got {extract:?}");
    }
}
