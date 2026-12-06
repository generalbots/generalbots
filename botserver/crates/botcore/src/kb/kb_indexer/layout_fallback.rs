//! #3102 — turns a parsed layout into knowledge-base chunks.
//!
//! The ordinary path cleans the extracted text (`clean_text` collapses every
//! whitespace run) and windows it blindly, which is fine for prose and wrong
//! for a document whose meaning lives in its structure. A layout parse knows
//! the page each block sits on, the heading that opens each section and the
//! rows of each table, so this module keeps that: chunks are cut along
//! headings, the heading path is embedded with the body, and the page travels
//! in the chunk metadata.
//!
//! Two typed outcomes:
//!
//! * [`LayoutExtract::has_structure`] — headings or tables survived: the
//!   structure-aware chunker addresses every chunk by section and page;
//! * otherwise the flattened text is quietly handed to the existing window
//!   chunker, so a scan of a single paragraph is still searchable, it just
//!   cannot name a section.

use super::super::document_processor::structure::{
    parse_structured_text, ChunkOptions, ChunkPermissions, StructuredChunker, StructuredDocument,
};
use super::super::document_processor::{DocumentProcessor, TextChunk};
use super::super::LayoutExtract;
use crate::kb::document_processor::ChunkMetadata;
use log::debug;

/// Version stamped on layout-derived chunks. The parser is deterministic for
/// one file, so a re-upload of the same bytes produces the same chunk ids; the
/// indexer replaces points by Drive key anyway.
const LAYOUT_VERSION: &str = "layout";

/// Upper bound for a payload read for the layout fallback. The ordinary
/// extractor refuses files above the format budget; this keeps a runaway
/// image from being read into memory twice.
const MAX_LAYOUT_BYTES: usize = 32 * 1024 * 1024;

/// Chunks one document, falling back to the layout parser when the ordinary
/// extractor refused the format or produced no text (#3102).
///
/// The fallback is additive: a document the plain path already reads never
/// reaches the parser, and a parser that cannot read the file leaves the
/// ordinary error/empty result untouched.
impl super::KbIndexer {
    pub(crate) async fn chunks_with_layout_fallback(
        &self,
        file_path: &std::path::Path,
        doc_path: &str,
    ) -> super::Result<Vec<TextChunk>> {
        match self.document_processor.process_document(file_path).await {
            Ok(chunks) if !chunks.is_empty() => Ok(chunks),
            Ok(empty) => match layout_chunks(&self.document_processor, file_path, doc_path).await {
                Some(chunks) => Ok(chunks),
                None => Ok(empty),
            },
            Err(error) => {
                match layout_chunks(&self.document_processor, file_path, doc_path).await {
                    Some(chunks) => Ok(chunks),
                    None => Err(error),
                }
            }
        }
    }
}

/// Layout chunks for one document, or `None` when the parser produced
/// nothing usable.
pub(crate) async fn layout_chunks(
    processor: &DocumentProcessor,
    file_path: &std::path::Path,
    doc_path: &str,
) -> Option<Vec<TextChunk>> {
    let file_name = file_path.file_name().and_then(|name| name.to_str())?;
    let data = match tokio::fs::read(file_path).await {
        Ok(data) => data,
        Err(error) => {
            debug!(
                "layout fallback cannot read {}: {error}",
                file_path.display()
            );
            return None;
        }
    };
    if data.is_empty() || data.len() > MAX_LAYOUT_BYTES {
        debug!(
            "layout fallback skipped for {}: {} bytes",
            file_path.display(),
            data.len()
        );
        return None;
    }
    let extract = super::super::document_processor::extract_layout(file_name, &data).await?;
    let chunks = chunks_from_extract(processor, &extract, file_path, doc_path);
    if chunks.is_empty() {
        debug!(
            "layout fallback produced no chunks for {}",
            file_path.display()
        );
        return None;
    }
    log::info!(
        "layout fallback indexed {} chunks from {} (the extractor produced none)",
        chunks.len(),
        file_path.display()
    );
    Some(chunks)
}

/// Chunks one layout extract. Pure apart from the flat window chunker it
/// delegates to, so both branches are unit tested offline.
pub(crate) fn chunks_from_extract(
    processor: &DocumentProcessor,
    extract: &LayoutExtract,
    file_path: &std::path::Path,
    doc_path: &str,
) -> Vec<TextChunk> {
    if !extract.has_structure() {
        let mut chunks = processor.chunk_text(&extract.plain_text, file_path);
        for chunk in &mut chunks {
            chunk.metadata.document_path = doc_path.to_string();
        }
        return chunks;
    }
    structure_chunks(extract, file_name_of(file_path), doc_path)
}

/// Cuts the structured text along headings, table rows and page markers.
///
/// The structure-aware chunker (`document_processor::structure`) is the one
/// pass in the codebase that reads this line format: a heading opens a scope,
/// a `[[PAGE:n]]` marker is inherited by the following elements, a table row
/// is never split across chunks, and every chunk embeds the active heading
/// breadcrumb with its body. The permissions it copies onto a chunk are not
/// persisted by the flat vector indexer (the point payload carries the Drive
/// key, which is what retrieval authorizes on).
fn structure_chunks(extract: &LayoutExtract, file_name: &str, doc_path: &str) -> Vec<TextChunk> {
    let elements = parse_structured_text(&extract.structured_text);
    if elements.is_empty() {
        return Vec::new();
    }
    let document = StructuredDocument {
        id: doc_path.to_string(),
        file: file_name.to_string(),
        version: LAYOUT_VERSION.to_string(),
        permissions: ChunkPermissions {
            tenant_id: String::new(),
            ..ChunkPermissions::default()
        },
        elements,
    };
    let structured = StructuredChunker::new(ChunkOptions::default()).chunk(&document);
    let total = structured.len();
    let mut offset = 0usize;
    let mut chunks = Vec::with_capacity(total);
    for (index, chunk) in structured.iter().enumerate() {
        let end = offset.saturating_add(chunk.text.chars().count());
        chunks.push(TextChunk {
            content: chunk.text.clone(),
            metadata: ChunkMetadata {
                document_path: doc_path.to_string(),
                document_title: chunk.heading_path.last().cloned(),
                chunk_index: index,
                total_chunks: total,
                start_char: offset,
                end_char: end,
                page_number: chunk.page.map(|page| page as usize),
            },
        });
        offset = end;
    }
    chunks
}

fn file_name_of(path: &std::path::Path) -> &str {
    path.file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("document")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn structured_extract() -> LayoutExtract {
        LayoutExtract {
            structured_text: [
                "# Ringkasan",
                "[[PAGE:1]]",
                "Total belanja 18.00",
                "",
                "## Rincian",
                "| 2 | Notebook | 18.00 |",
                "",
                "# Lampiran",
                "[[PAGE:2]]",
                "Tanda tangan",
            ]
            .join("\n"),
            plain_text:
                "Ringkasan Total belanja 18.00 Rincian Notebook 18.00 Lampiran Tanda tangan"
                    .to_string(),
            page_count: 2,
            section_count: 2,
            table_count: 1,
            warnings: Vec::new(),
        }
    }

    #[test]
    fn structure_survives_into_every_chunk() {
        let extract = structured_extract();
        let chunks = chunks_from_extract(
            &DocumentProcessor::default(),
            &extract,
            std::path::Path::new("receipt.pdf"),
            "docs/receipt.pdf",
        );
        assert!(!chunks.is_empty());
        let joined: String = chunks.iter().map(|chunk| chunk.content.as_str()).collect();
        assert!(
            joined.contains("Ringkasan"),
            "the section travels in the text"
        );
        assert!(joined.contains("Notebook"), "the table row is kept");
        let paged: Vec<usize> = chunks
            .iter()
            .filter_map(|chunk| chunk.metadata.page_number)
            .collect();
        assert!(paged.contains(&1), "the chunk keeps its page: {paged:?}");
        assert!(chunks
            .iter()
            .all(|chunk| chunk.metadata.document_path == "docs/receipt.pdf"));
    }

    /// A scan of one paragraph has no headings: it falls back to the flat
    /// window, so it is still ingested, just not addressed by section.
    #[test]
    fn text_without_structure_uses_the_flat_window() {
        let extract = LayoutExtract {
            structured_text: "only one flat line".to_string(),
            plain_text: "only one flat line of a simple receipt".to_string(),
            page_count: 1,
            section_count: 0,
            table_count: 0,
            warnings: Vec::new(),
        };
        let chunks = chunks_from_extract(
            &DocumentProcessor::default(),
            &extract,
            std::path::Path::new("photo.png"),
            "docs/photo.png",
        );
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].metadata.document_path, "docs/photo.png");
        assert!(chunks[0].metadata.page_number.is_none());
    }

    /// Nothing to embed is nothing to index: the caller keeps "zero chunks".
    #[test]
    fn an_empty_extract_has_no_chunks() {
        let chunks = chunks_from_extract(
            &DocumentProcessor::default(),
            &LayoutExtract::default(),
            std::path::Path::new("empty.pdf"),
            "docs/empty.pdf",
        );
        assert!(chunks.is_empty());
    }
}
