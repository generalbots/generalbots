//! Block model of a document recovered from the editor HTML.
//!
//! The tokenizer lives in [`super::builder`]; this module owns the types every
//! other stage consumes, so layout and the PDF writer never parse HTML.

use super::table::Table;

/// A stretch of text sharing one emphasis combination.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InlineRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub mono: bool,
}

/// Structural role of a block, carried into layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Heading(u8),
    Paragraph,
    /// `indent` is the nesting depth; `marker` is the rendered label (`1.`).
    ListItem { indent: u8, marker: String },
    Blockquote,
    Code,
    /// Explicit page break (`<div class="gb-doc-page-break">` or `<hr>`).
    PageBreak,
    /// Data table with optional repeating header row.
    Table(Table),
    /// `<img>`: `src` may be a JPEG data URI, `alt` is the alternative text.
    Image { src: String, alt: String },
    /// Embedded object the text pipeline cannot represent (`<iframe>`, …).
    /// A strict export refuses it with 415; the default export shows a label.
    Unsupported { tag: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub runs: Vec<InlineRun>,
    /// Heading `id` attribute: becomes an internal PDF destination so a TOC
    /// entry can jump to it (#2252).
    pub anchor: Option<String>,
    /// First same-document `#fragment` link in the block: becomes a clickable
    /// internal PDF link over the block's lines (#2252).
    pub link: Option<String>,
}

impl Block {
    /// Plain text of the block, used by tests and by future text exports.
    pub fn text(&self) -> String {
        self.runs.iter().map(|run| run.text.as_str()).collect()
    }
}

/// Converts editor HTML into the block model used by layout.
///
/// Handles the tags the editor and the DOCX importer emit: headings,
/// paragraphs/divs, ordered and unordered lists, blockquotes, code, tables,
/// images, inline `<strong>`/`<em>` and the page-break markers.
pub fn parse_blocks(html: &str) -> Vec<Block> {
    super::builder::parse(html)
}
