mod office_preview;
mod ooxml_extract;
mod rtf;
mod types;

pub use office_preview::office_html;

pub use types::{ChunkMetadata, DocumentFormat, DocumentMetadata, TextChunk};

use anyhow::Result;
use botlib::security::command_guard::SafeCommand;
use log::{debug, info, warn};
use std::collections::HashMap;
use std::path::Path;
use tokio::io::AsyncReadExt;

#[derive(Debug)]
pub struct DocumentProcessor {
    chunk_size: usize,
    chunk_overlap: usize,
}

mod chunk_size;
mod document_processor;
mod extract_text_from_word_document;
mod fallback_text_extraction;
pub mod layout_seam;
mod strip_html_tags;
pub mod structure;

pub use layout_seam::{
    extract_layout, layout_extraction_available, register_layout_extractor, LayoutExtract,
    LayoutExtractor,
};
