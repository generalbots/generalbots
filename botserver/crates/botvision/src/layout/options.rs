//! Request and knobs of the layout parser (#3091).

use serde::{Deserialize, Serialize};

/// Pages parsed when the caller does not say otherwise.
pub const DEFAULT_MAX_PAGES: usize = 50;

/// A document handed to the parser.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSource {
    /// File bytes.
    pub data: Vec<u8>,
    /// Caller identifier; generated when absent.
    pub document_id: Option<String>,
    /// Name sent to the OCR engine.
    pub file_name: String,
    /// Declared media type; the magic bytes still decide.
    pub mime_type: String,
}

impl LayoutSource {
    /// Builds a source from raw bytes and a name.
    pub fn new(data: Vec<u8>, file_name: impl Into<String>, mime_type: impl Into<String>) -> Self {
        Self {
            data,
            document_id: None,
            file_name: file_name.into(),
            mime_type: mime_type.into(),
        }
    }

    /// Attaches a caller identifier.
    pub fn with_document_id(mut self, document_id: impl Into<String>) -> Self {
        self.document_id = Some(document_id.into());
        self
    }
}

/// What the parser is allowed to do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParseOptions {
    /// Call the OCR engine for pages without a text layer.
    pub ocr: bool,
    /// Language hint handed to the engine.
    pub language: Option<String>,
    /// Page budget; a longer document is truncated with a warning.
    pub max_pages: usize,
    /// Group aligned lines into structured table cells.
    pub tables: bool,
    /// Mark formula lines and transliterate them.
    pub formulas: bool,
}

impl Default for ParseOptions {
    fn default() -> Self {
        Self {
            ocr: true,
            language: None,
            max_pages: DEFAULT_MAX_PAGES,
            tables: true,
            formulas: true,
        }
    }
}
