//! #3102 — the seam that lets a layout parser feed the knowledge-base
//! ingestion path without `botcore` depending on the parser crate.
//!
//! A scan or a photo of a receipt has no text layer: the ordinary extractor
//! either refuses the format (an image) or succeeds with empty output (a
//! scanned PDF), so the document was marked indexed with zero chunks and its
//! content was lost. The parser that reads it (`botvision::layout`) lives
//! above this crate — `botvision` already depends on `botcore`, so naming it
//! here would close a dependency cycle.
//!
//! The seam inverts that edge: a host that owns a layout parser registers one
//! [`LayoutExtractor`] at boot, and the indexer asks for it only after the
//! ordinary extraction produced nothing. An unregistered host keeps exactly
//! the previous behaviour.
//!
//! [`LayoutExtract`] is the typed contract both sides agree on: text plus the
//! structure that survived parsing. [`LayoutExtract::has_structure`] tells the
//! indexer whether to chunk along headings/tables or to fall back to the flat
//! window, so a document without structure is still ingested, only addressed
//! less precisely.

use async_trait::async_trait;
use std::sync::{Arc, OnceLock, RwLock};

/// What a layout parser answers for one document.
///
/// `structured_text` is the line format the structure-aware chunker reads:
/// `# Heading` lines, `[[PAGE:n]]` markers and `| cell | cell |` table rows.
/// `plain_text` is the flattened reading order, used when parsing produced
/// text but no headings or tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutExtract {
    /// Structured text: headings, page markers and pipe-table rows.
    pub structured_text: String,
    /// Flattened reading order — the typing fallback when nothing structured
    /// survived the parse.
    pub plain_text: String,
    /// Pages the parser read, including the ones that failed.
    pub page_count: usize,
    /// Heading scopes found in the document.
    pub section_count: usize,
    /// Tables found in the document.
    pub table_count: usize,
    /// Pages that could not be read; the caller logs them, never aborts.
    pub warnings: Vec<String>,
}

impl LayoutExtract {
    /// True when there is nothing to embed: an empty scan, a refused payload.
    pub fn is_empty(&self) -> bool {
        self.structured_text.trim().is_empty() && self.plain_text.trim().is_empty()
    }

    /// True when the document carries headings or tables, i.e. when chunking
    /// along the structure is worth it instead of the flat window.
    pub fn has_structure(&self) -> bool {
        (self.section_count > 0 || self.table_count > 0) && !self.structured_text.trim().is_empty()
    }
}

/// A layout parser the ingestion path may call.
///
/// Implementations must be cheap to clone (the registry hands out an `Arc`),
/// must not panic on malformed bytes and must answer `Ok(None)` for a document
/// that produced no text at all.
#[async_trait]
pub trait LayoutExtractor: Send + Sync {
    /// True when this parser can read the file name's format.
    fn supports(&self, file_name: &str) -> bool;

    /// Parses one payload. An error carries a short, client-safe sentence:
    /// no path, no stack trace, nothing that leaks the host layout.
    async fn extract(&self, file_name: &str, data: &[u8]) -> Result<Option<LayoutExtract>, String>;
}

static EXTRACTOR: OnceLock<RwLock<Option<Arc<dyn LayoutExtractor>>>> = OnceLock::new();

fn registry() -> &'static RwLock<Option<Arc<dyn LayoutExtractor>>> {
    EXTRACTOR.get_or_init(|| RwLock::new(None))
}

/// Registers the process-wide layout parser. The first registration wins: a
/// second one is ignored and logged, so two boot paths cannot fight over the
/// same sink.
pub fn register_layout_extractor(extractor: Arc<dyn LayoutExtractor>) {
    let registry = registry();
    let mut slot = match registry.write() {
        Ok(slot) => slot,
        Err(poisoned) => {
            log::error!("layout extractor registry was poisoned; recovering the slot");
            poisoned.into_inner()
        }
    };
    if slot.is_some() {
        log::debug!("layout extractor already registered; keeping the first one");
        return;
    }
    *slot = Some(extractor);
    log::info!("layout extractor registered for the knowledge-base ingestion path");
}

/// True when some host registered a layout parser.
pub fn layout_extraction_available() -> bool {
    match registry().read() {
        Ok(slot) => slot.is_some(),
        Err(poisoned) => {
            log::error!("layout extractor registry was poisoned while reading");
            poisoned.into_inner().is_some()
        }
    }
}

fn registered() -> Option<Arc<dyn LayoutExtractor>> {
    match registry().read() {
        Ok(slot) => slot.clone(),
        Err(poisoned) => {
            log::error!("layout extractor registry was poisoned while reading");
            poisoned.into_inner().clone()
        }
    }
}

/// Parses one payload through the registered parser.
///
/// Answers `None` when no parser is registered, the parser does not read this
/// format, or the parse produced no text. Every failure is a log line: the
/// indexer keeps its own flow and reports "zero chunks" as before.
pub async fn extract_layout(file_name: &str, data: &[u8]) -> Option<LayoutExtract> {
    let extractor = registered()?;
    if !extractor.supports(file_name) {
        log::debug!("layout parser does not read {file_name}; keeping zero chunks");
        return None;
    }
    match extractor.extract(file_name, data).await {
        Ok(Some(extract)) if !extract.is_empty() => {
            for warning in &extract.warnings {
                log::warn!("layout parse of {file_name}: {warning}");
            }
            Some(extract)
        }
        Ok(Some(_)) => {
            log::info!("layout parse of {file_name} produced no text");
            None
        }
        Ok(None) => None,
        Err(reason) => {
            log::warn!("layout parse of {file_name} failed: {reason}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeExtractor;

    #[async_trait]
    impl LayoutExtractor for FakeExtractor {
        fn supports(&self, file_name: &str) -> bool {
            file_name.ends_with(".fake")
        }

        async fn extract(
            &self,
            file_name: &str,
            _data: &[u8],
        ) -> Result<Option<LayoutExtract>, String> {
            if file_name == "broken.fake" {
                return Err("unreadable".to_string());
            }
            Ok(Some(LayoutExtract {
                structured_text: "# Ringkas\n[[PAGE:1]]\n| a | b |".to_string(),
                plain_text: "Ringkas a b".to_string(),
                page_count: 1,
                section_count: 1,
                table_count: 1,
                warnings: Vec::new(),
            }))
        }
    }

    #[test]
    fn an_empty_extract_is_not_structure() {
        let extract = LayoutExtract {
            plain_text: "flat".to_string(),
            ..LayoutExtract::default()
        };
        assert!(!extract.is_empty());
        assert!(
            !extract.has_structure(),
            "text without headings has no structure"
        );
    }

    #[test]
    fn markers_make_an_extract_structured() {
        let extract = LayoutExtract {
            structured_text: "# Contact\n| 1 | 2 |".to_string(),
            plain_text: "Contact 1 2".to_string(),
            section_count: 1,
            table_count: 1,
            ..LayoutExtract::default()
        };
        assert!(extract.has_structure());
    }

    /// Registering is idempotent and the registered parser only answers for
    /// the formats it declares; a refused payload is no text, not an abort.
    /// (One test owns the process-wide registry so parallel tests stay
    /// deterministic.)
    #[tokio::test]
    async fn a_registered_parser_is_asked_only_for_its_formats() {
        register_layout_extractor(Arc::new(FakeExtractor));
        assert!(layout_extraction_available());
        assert!(extract_layout("receipt.fake", b"bytes").await.is_some());
        assert!(extract_layout("receipt.png", b"bytes").await.is_none());
        assert!(
            extract_layout("broken.fake", b"bytes").await.is_none(),
            "a refused payload is no text, not an abort"
        );
    }
}
