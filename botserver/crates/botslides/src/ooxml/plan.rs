//! The patch plan: what the preserve path asks the package to rewrite (#3268).
//!
//! The plan is addressed by the *source* coordinates the scanner reports —
//! shape index in document order, source paragraph index inside that shape,
//! row/column inside that table. Byte offsets never leave `ooxml::patch`, so a
//! plan stays valid even though the patch re-scans the XML it is about to edit.

/// A rectangle in the editor's pixel space (72 dpi; 12 700 EMU per pixel).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeometryPx {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl GeometryPx {
    /// Whether two rectangles are the same within half a pixel — the rounding
    /// of `px → EMU → px` must never turn an untouched shape into a patch.
    pub fn differs_from(&self, other: &Self) -> bool {
        const TOLERANCE: f64 = 0.5;
        (self.x - other.x).abs() > TOLERANCE
            || (self.y - other.y).abs() > TOLERANCE
            || (self.width - other.width).abs() > TOLERANCE
            || (self.height - other.height).abs() > TOLERANCE
    }
}

/// The minimal run/paragraph formatting the canvas carries (#3268).
///
/// Import mirrors the package into these fields, so an untouched deck compares
/// equal on both sides and a save rewrites nothing. A difference is therefore
/// always an edit the user made, and `None` means "the package holds no
/// explicit value" — clearing a value the source had removes its element.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TextFormat {
    /// `<a:rPr b="1">`: bold run.
    pub bold: Option<bool>,
    /// `<a:rPr i="1">`: italic run.
    pub italic: Option<bool>,
    /// Font size in editor pixels (`a:rPr/@sz` = px * 75).
    pub size_px: Option<f64>,
    /// Explicit `RRGGBB` run colour, lower case.
    pub color: Option<String>,
    /// `<a:latin typeface="...">` of the run.
    pub font: Option<String>,
    /// `left` | `center` | `right` | `justify`, from `a:pPr/@algn`.
    pub align: Option<String>,
}

/// One paragraph edit, addressed by its position in the source shape.
#[derive(Debug, Clone, PartialEq)]
pub enum ParagraphOp {
    /// The paragraph text changed: rewrite its first run, empty the rest.
    Rewrite { index: usize, text: String },
    /// The paragraph no longer exists in the model: drop the whole `<a:p>`.
    Remove { index: usize },
    /// The model holds a paragraph the source does not: insert a copy of
    /// `anchor` (its paragraph properties and run properties) before/after it.
    Insert {
        anchor: usize,
        after: bool,
        text: String,
    },
}

/// What one shape of a slide needs.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapePatch {
    /// Index in the slide's `p:sp` document order.
    pub shape: usize,
    pub paragraphs: Vec<ParagraphOp>,
    /// A model rectangle that differs from the package one.
    pub geometry: Option<GeometryPx>,
    /// Text formatting the model changed; `None` when the package already
    /// holds exactly what the canvas shows (#3268).
    pub format: Option<TextFormat>,
}

/// One table cell whose text the model changed.
#[derive(Debug, Clone, PartialEq)]
pub struct CellEdit {
    pub row: usize,
    pub column: usize,
    pub text: String,
}

/// What one table of a slide needs.
#[derive(Debug, Clone, PartialEq)]
pub struct TablePatch {
    /// Index in the slide's `p:graphicFrame` table order.
    pub table: usize,
    pub cells: Vec<CellEdit>,
}

/// Everything one slide part needs; an empty plan means "keep the part".
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SlidePatch {
    pub part: String,
    pub shapes: Vec<ShapePatch>,
    pub tables: Vec<TablePatch>,
}

impl SlidePatch {
    pub fn is_empty(&self) -> bool {
        self.shapes.iter().all(|shape| {
            shape.paragraphs.is_empty() && shape.geometry.is_none() && shape.format.is_none()
        }) && self.tables.iter().all(|table| table.cells.is_empty())
    }
}
