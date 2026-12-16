//! Value types for the document layout parser (#3091).
//!
//! Every geometry is normalised to the page's *visual* frame: `x`/`y` are the
//! top-left corner, `width`/`height` the extent, all in `0.0..=1.0` with `y`
//! growing downwards. A rotated page is normalised before any block is built,
//! so a consumer never has to reason about `/Rotate`.

use serde::{Deserialize, Serialize};

/// Container of the parsed document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// A PDF, born-digital or scanned.
    Pdf,
    /// A single image (photo of a receipt, scan, screenshot).
    Image,
}

/// Where a block's geometry comes from. Consumers that need pixel-accurate
/// boxes can filter on this instead of guessing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BboxSource {
    /// Measured glyph by glyph from the PDF text layer.
    TextLayer,
    /// Reported by the OCR engine.
    Engine,
    /// Reconstructed from the reading order when no geometry was available.
    Reconstructed,
}

/// Semantic role of a block inside a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockKind {
    Title,
    Heading,
    Text,
    ListItem,
    Table,
    Formula,
    Image,
    Handwriting,
    Stamp,
    Header,
    Footer,
    Caption,
    Unknown,
}

/// Per-page outcome of the layout pass. A scan without a text layer and without
/// an OCR answer stays `Failed` with a sanitized reason instead of blocking the
/// rest of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageStatus {
    /// Blocks were produced.
    Completed,
    /// OCR was needed and answered.
    OcrCompleted,
    /// Page could not be read; `error` carries the sanitized reason.
    Failed,
}

/// Normalised rectangle in the page's visual frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct BoundingBox {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BoundingBox {
    /// Builds a box clamped into `0.0..=1.0`; a negative extent collapses to 0.
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        let width = width.max(0.0);
        let height = height.max(0.0);
        let x = x.clamp(0.0, 1.0);
        let y = y.clamp(0.0, 1.0);
        Self {
            x,
            y,
            width: width.min(1.0 - x),
            height: height.min(1.0 - y),
        }
    }

    /// Builds a box from two corners, accepting them in any order.
    pub fn from_corners(x0: f32, y0: f32, x1: f32, y1: f32) -> Self {
        Self::new(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs())
    }

    /// Smallest box covering both inputs.
    pub fn union(self, other: Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = self.right().max(other.right());
        let y1 = self.bottom().max(other.bottom());
        Self::from_corners(x0, y0, x1, y1)
    }

    /// Right edge (`x + width`).
    pub fn right(self) -> f32 {
        self.x + self.width
    }

    /// Bottom edge (`y + height`).
    pub fn bottom(self) -> f32 {
        self.y + self.height
    }

    /// Horizontal centre.
    pub fn center_x(self) -> f32 {
        self.x + self.width / 2.0
    }

    /// Vertical centre.
    pub fn center_y(self) -> f32 {
        self.y + self.height / 2.0
    }

    /// Area in normalised units; zero for a degenerate box.
    pub fn area(self) -> f32 {
        self.width * self.height
    }

    /// Fraction of `self` covered by the intersection with `other`.
    pub fn overlap_ratio(self, other: Self) -> f32 {
        let width = self.right().min(other.right()) - self.x.max(other.x);
        let height = self.bottom().min(other.bottom()) - self.y.max(other.y);
        if width <= 0.0 || height <= 0.0 {
            return 0.0;
        }
        let intersection = width * height;
        let base = self.area();
        if base <= 0.0 {
            return 0.0;
        }
        (intersection / base).clamp(0.0, 1.0)
    }

    /// True when the box has a usable extent.
    pub fn is_valid(self) -> bool {
        self.width > 0.0 && self.height > 0.0 && self.width <= 1.0 && self.height <= 1.0
    }
}

/// One cell of a table block. `row`/`column` are zero-based.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableCell {
    pub row: u32,
    pub column: u32,
    pub text: String,
    pub bbox: BoundingBox,
    pub row_span: u32,
    pub column_span: u32,
}

/// One layout unit: a paragraph, a heading, a table, a formula, a stamp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// Stable within a document: `p{page}-b{reading_order}`.
    pub id: String,
    pub kind: BlockKind,
    pub text: String,
    pub bbox: BoundingBox,
    /// Zero-based position in the page's reading order.
    pub reading_order: u32,
    /// `0.0..=1.0`; `1.0` for text measured from the PDF text layer.
    pub confidence: f32,
    pub bbox_source: BboxSource,
    /// Table blocks only: row-major cells with their own boxes.
    pub cells: Option<Vec<TableCell>>,
    /// Formula blocks only: a normalised representation.
    pub latex: Option<String>,
}

/// One word-level review unit from the OCR engine (#4000).
///
/// The reviewer only needs what can be checked against the source: the text,
/// the box it came from (when the engine measured one) and the engine's own
/// score. `confidence` stays `None` when the engine returned no score; a
/// missing score is never rewritten as zero.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewWord {
    /// Stable within the recorded run: `p{page}-w{index}`.
    pub id: String,
    pub text: String,
    /// Normalised to the page's visual frame; `None` when no box was reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bbox: Option<BoundingBox>,
    /// `0.0..=1.0`; `None` when the engine gave no score.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
    /// One-based page number the word belongs to.
    pub page: u32,
}

/// Layout of a single page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageLayout {
    /// One-based page number.
    pub page: u32,
    /// Visual frame width (PDF points or image pixels).
    pub width: f32,
    /// Visual frame height (PDF points or image pixels).
    pub height: f32,
    /// Display rotation applied when normalising, in degrees.
    pub rotation_deg: u32,
    pub status: PageStatus,
    /// Ordered by reading order.
    pub blocks: Vec<Block>,
    /// Word-level review units, when the OCR engine answered with words.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<ReviewWord>,
    /// Sanitized reason when `status` is `Failed`.
    pub error: Option<String>,
}

/// Layout of a whole document: the machine-readable export.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocumentLayout {
    /// Caller-supplied identifier, or a generated one.
    pub document_id: String,
    pub source: SourceKind,
    pub page_count: u32,
    pub pages: Vec<PageLayout>,
    /// Non-fatal observations (a page skipped, a cap reached, a failed OCR).
    pub warnings: Vec<String>,
    /// Markdown rendering, tables included as pipe tables.
    pub markdown: String,
    /// Flattened text in reading order — what Drive search and the knowledge
    /// base index.
    pub searchable_text: String,
}

impl DocumentLayout {
    /// Stable, machine-readable JSON export (pretty-printed, field order fixed
    /// by the struct definition, no wall-clock values inside the pages).
    pub fn to_json_value(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or_else(|e| {
            log::error!("layout export failed to serialize: {e}");
            serde_json::Value::Null
        })
    }

    /// Every block of every page, in reading order.
    pub fn blocks(&self) -> impl Iterator<Item = &Block> {
        self.pages.iter().flat_map(|page| page.blocks.iter())
    }

    /// Table blocks with the page they belong to.
    pub fn tables(&self) -> Vec<(&PageLayout, &Block)> {
        self.pages
            .iter()
            .flat_map(|page| {
                page.blocks
                    .iter()
                    .filter(|block| block.kind == BlockKind::Table)
                    .map(move |block| (page, block))
            })
            .collect()
    }

    /// `(page, status, sanitized reason)` per page — the job queue's per-page
    /// status view.
    pub fn page_statuses(&self) -> Vec<(u32, PageStatus, Option<String>)> {
        self.pages
            .iter()
            .map(|page| (page.page, page.status, page.error.clone()))
            .collect()
    }
}
