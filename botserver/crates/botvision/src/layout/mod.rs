//! Document layout parsing (#3091).
//!
//! The pipeline: classify the payload, read every page (PDF text layer with
//! real glyph positions, or an image header), normalise rotation, ask the
//! registered OCR engine for the pages that have no text layer — a scanned PDF
//! page is sent as its own embedded JPEG, because the engine decodes images —
//! then build blocks, tables, formulas and the reading order. Three outputs come
//! out of the same blocks — markdown, structured JSON and flattened text for
//! search.
//!
//! Everything is synchronous except the single engine call, so a caller can
//! await [`parse_document`] from a handler or from the knowledge-base
//! ingestion path without a runtime of its own.

pub mod analyze;
pub mod blocks;
pub mod errors;
pub mod formulas;
pub mod geometry;
pub mod images;
pub mod ocr;
pub mod ocr_response;
pub mod options;
pub mod pdf;
pub mod pdf_images;
pub mod raw;
pub mod reading_order;
pub mod render;
pub mod special;
pub mod tables;
pub mod text_tables;
pub mod types;

#[cfg(test)]
mod tests;

pub use errors::LayoutError;
pub use ocr::{
    EngineFailure, EnginePage, EngineRequest, EngineResponse, LayoutOcrEngine, MissingEngine,
    ReqwestOcrEngine,
};
pub use options::{LayoutSource, ParseOptions, DEFAULT_MAX_PAGES};
pub use types::{
    Block, BlockKind, BoundingBox, DocumentLayout, PageLayout, PageStatus, ReviewWord, SourceKind,
    TableCell,
};

use std::sync::Arc;

use uuid::Uuid;

/// Shortest payload that can be a document.
pub const MIN_DOCUMENT_BYTES: usize = 8;

/// One page's progress, reported while a job runs.
#[derive(Debug, Clone, PartialEq)]
pub struct PageProgress {
    pub page: u32,
    pub status: PageStatus,
    pub blocks: usize,
    /// Sanitized reason when the page failed.
    pub error: Option<String>,
}

/// Parses a document into text blocks, tables, formulas, reading order and
/// bounding boxes.
///
/// `engine` is only called for pages without a text layer, so a born-digital
/// PDF never pays for an OCR round-trip.
pub async fn parse_document(
    source: &LayoutSource,
    options: &ParseOptions,
    engine: &dyn LayoutOcrEngine,
    progress: Option<Arc<dyn Fn(&PageProgress) + Send + Sync>>,
) -> Result<DocumentLayout, LayoutError> {
    let data = &source.data;
    if data.len() < MIN_DOCUMENT_BYTES {
        return Err(LayoutError::CorruptFile);
    }
    if data.len() > images::MAX_DOCUMENT_BYTES {
        return Err(LayoutError::PayloadTooLarge);
    }

    let kind = classify(data, &source.mime_type)?;
    let mut warnings: Vec<String> = Vec::new();
    let raw_pages = match kind {
        SourceKind::Pdf => pdf::read_pages(data, options.max_pages)?,
        SourceKind::Image => match images::detect(data) {
            Some(info) => vec![raw::RawPage {
                page: 1,
                width: info.width.max(1) as f32,
                height: info.height.max(1) as f32,
                rotation_deg: 0,
                words: Vec::new(),
                error: None,
                image: None,
            }],
            None => return Err(LayoutError::CorruptFile),
        },
    };
    if raw_pages.len() > options.max_pages {
        warnings.push(format!(
            "only the first {} pages were parsed",
            options.max_pages
        ));
    }

    // A scanned page hands its embedded image to the engine; the bytes stay on
    // the raw page only, so the normalised page stays small. The vector is cut
    // to the same page budget as the parsed pages.
    let mut page_images = raw_pages
        .iter()
        .map(|page| page.image.clone())
        .collect::<Vec<_>>();
    page_images.truncate(options.max_pages);
    let mut pages = raw_pages
        .into_iter()
        .take(options.max_pages)
        .map(|page| page.normalize())
        .collect::<Vec<_>>();

    let engine_response = if needs_engine(&pages, options) {
        recognize(source, kind, engine, options, &page_images, &mut warnings).await
    } else {
        None
    };

    let mut layout_pages = Vec::with_capacity(pages.len());
    for page in &pages {
        let built = analyze::build_page(page, engine_response.as_ref(), pages.len(), options);
        if let Some(sink) = progress.as_ref() {
            sink(&PageProgress {
                page: built.page,
                status: built.status,
                blocks: built.blocks.len(),
                error: built.error.clone(),
            });
        }
        layout_pages.push(built);
    }
    pages.clear();

    let (markdown, searchable_text) = render::render(&layout_pages);
    let document_id = source
        .document_id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    Ok(DocumentLayout {
        document_id,
        source: kind,
        page_count: layout_pages.len() as u32,
        pages: layout_pages,
        warnings,
        markdown,
        searchable_text,
    })
}

/// Classifies the payload from its magic bytes, with the declared type only as
/// a fallback.
fn classify(data: &[u8], mime_type: &str) -> Result<SourceKind, LayoutError> {
    let head = &data[..data.len().min(1024)];
    if head.windows(5).any(|window| window == b"%PDF-") {
        return Ok(SourceKind::Pdf);
    }
    if images::detect(data).is_some() {
        return Ok(SourceKind::Image);
    }
    if mime_type.trim().eq_ignore_ascii_case("application/pdf") {
        return Ok(SourceKind::Pdf);
    }
    Err(LayoutError::UnsupportedMedia)
}

/// True when at least one page has no text layer and OCR is wanted.
fn needs_engine(pages: &[raw::NormalizedPage], options: &ParseOptions) -> bool {
    options.ocr && engine_pages(pages) > 0
}

/// Pages without a text layer.
fn engine_pages(pages: &[raw::NormalizedPage]) -> usize {
    pages.iter().filter(|page| page.is_empty()).count()
}

/// Asks the engine for the pages that need it. A failure is a warning, never a
/// document failure: the pages that have a text layer still parse.
///
/// A scanned PDF is sent as the page's own embedded JPEG, because the OCR
/// component decodes images rather than PDFs. When no page image could be
/// extracted the whole document is offered instead, which the engines that do
/// accept PDFs can still read.
async fn recognize(
    source: &LayoutSource,
    kind: SourceKind,
    engine: &dyn LayoutOcrEngine,
    options: &ParseOptions,
    page_images: &[Option<raw::PageImage>],
    warnings: &mut Vec<String>,
) -> Option<EngineResponse> {
    if !engine.is_configured() {
        warnings.push(
            "OCR engine is not configured; pages without a text layer were skipped".to_string(),
        );
        return None;
    }
    let document_id = source
        .document_id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    if kind == SourceKind::Pdf && page_images.iter().any(Option::is_some) {
        let mut merged: Vec<EnginePage> = Vec::new();
        for (index, image) in page_images.iter().enumerate() {
            let Some(image) = image.as_ref() else {
                continue;
            };
            let page = index as u32 + 1;
            let request = EngineRequest {
                document_id: document_id.clone(),
                file_name: source.file_name.clone(),
                mime_type: image.mime_type.to_string(),
                data: image.data.clone(),
                page: Some(page),
                language: options.language.clone(),
            };
            match engine.recognize(&request).await {
                Ok(response) => {
                    for engine_page in response.pages {
                        // The engine read one page, so an answer that does not
                        // number itself belongs to the page just sent.
                        merged.push(EnginePage {
                            page: engine_page.page.or(Some(page)),
                            ..engine_page
                        });
                    }
                }
                Err(failure) => {
                    log::warn!(
                        "layout engine call for page {page} failed: {}",
                        failure.message()
                    );
                    warnings.push(failure.message());
                }
            }
        }
        if merged.is_empty() {
            return None;
        }
        return Some(EngineResponse { pages: merged });
    }

    let mime_type = match kind {
        SourceKind::Pdf => "application/pdf".to_string(),
        SourceKind::Image => {
            if source.mime_type.starts_with("image/") {
                source.mime_type.clone()
            } else {
                "image/png".to_string()
            }
        }
    };
    let request = EngineRequest {
        document_id,
        file_name: source.file_name.clone(),
        mime_type,
        data: source.data.clone(),
        page: None,
        language: options.language.clone(),
    };
    match engine.recognize(&request).await {
        Ok(response) => Some(response),
        Err(failure) => {
            log::warn!("layout engine call failed: {}", failure.message());
            warnings.push(failure.message());
            None
        }
    }
}
