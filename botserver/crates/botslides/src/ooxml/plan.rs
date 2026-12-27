//! The patch plan: what the preserve path asks the package to rewrite (#3268).
//!
//! The plan is addressed by the *source* coordinates the scanner reports —
//! shape index in document order, source paragraph index inside that shape,
//! row/column inside that table. Byte offsets never leave `ooxml::patch`, so a
//! plan stays valid even though the patch re-scans the XML it is about to edit.

/// EMU per editor pixel (72 dpi).
pub const EMU_PER_PX: f64 = 12_700.0;

/// The extent a frame with no authored size is drawn at: half an editor pixel.
/// A rule saved without a height (`a:ext/@cy="0"`) still paints as a line
/// instead of vanishing, while every real extent keeps the author's size.
pub const MIN_EXTENT_PX: f64 = 0.5;

/// One authored EMU extent in editor pixels (#3812).
///
/// The package stores true EMU, so a 4.8 CSS px divider keeps its 45 720 EMU
/// (3.6 editor px at 72 dpi) instead of the 20 px block the pointer-sized
/// minimum produced. Only a zero extent is lifted now, and only to
/// [`MIN_EXTENT_PX`], so a degenerate frame remains visible as a line.
pub fn extent_px(emu: i64) -> f64 {
    let px = emu as f64 / EMU_PER_PX;
    if px > 0.0 {
        px
    } else {
        MIN_EXTENT_PX
    }
}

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
    /// Non-finite model values are always an edit so they reach the range
    /// refusal instead of comparing false against every authored rectangle.
    pub fn differs_from(&self, other: &Self) -> bool {
        const TOLERANCE: f64 = 0.5;
        !self.is_finite()
            || !other.is_finite()
            || (self.x - other.x).abs() > TOLERANCE
            || (self.y - other.y).abs() > TOLERANCE
            || (self.width - other.width).abs() > TOLERANCE
            || (self.height - other.height).abs() > TOLERANCE
    }

    /// True when every coordinate is a finite number.
    pub fn is_finite(&self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.width.is_finite()
            && self.height.is_finite()
    }

    /// The four authored coordinates quantized once to EMU, or `None` when a
    /// value is non-finite or outside the safe EMU range.
    pub fn emu_values(&self) -> Option<[i64; 4]> {
        let values = [self.x, self.y, self.width, self.height];
        let mut out = [0i64; 4];
        for (index, value) in values.iter().enumerate() {
            out[index] = super::edits::emu_value(*value)?;
        }
        Some(out)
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
    /// Bullet glyph (`•`) from `a:pPr/a:buChar`, or `auto` for `a:buAutoNum`.
    pub bullet: Option<String>,
    /// Right-to-left paragraph direction, from `a:pPr/@rtl`.
    pub rtl: Option<bool>,
}

/// One run's new unescaped text in an explicit cross-run replacement (#4845).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunTextEdit {
    /// Run index inside the source paragraph's `<a:t>` order.
    pub run: usize,
    pub text: String,
}

/// One paragraph edit, addressed by its position in the source shape.
#[derive(Debug, Clone, PartialEq)]
pub enum ParagraphOp {
    /// The paragraph text changed. `run` selects the run whose `<a:t>` span
    /// may be edited; `None` lets the patch infer one only when unambiguous.
    /// `text` is always the complete new paragraph text.
    Rewrite {
        index: usize,
        run: Option<usize>,
        text: String,
    },
    /// Explicit cross-run (or explicit UTF-16 range) replacement (#4845).
    /// Only the listed `a:t` nodes are patched; `combined` is the validated
    /// concatenation of the resulting runs.
    RewriteRuns {
        index: usize,
        edits: Vec<RunTextEdit>,
        combined: String,
    },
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

/// A shape fill edit written as the `p:spPr` fill child (#4194).
#[derive(Debug, Clone, PartialEq)]
pub enum FillEdit {
    /// Solid `srgbClr` with the canvas colour (`rrggbb`, lower case) and the
    /// authored/canvas alpha when one is present.
    Solid { color: String, opacity: Option<f64> },
    /// Explicit `a:noFill` (the canvas cleared the fill).
    None,
}

/// What one shape of a slide needs.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapePatch {
    /// Index in the slide's `p:sp` document order. Retained as the fallback
    /// address for shapes with no `p:cNvPr/@id` and legacy callers.
    pub shape: usize,
    /// Persisted nonvisual shape id (`p:cNvPr/@id`) when the source names one.
    /// The patch resolves this id first so a source reorder cannot redirect an
    /// edit to another shape.
    pub shape_id: Option<u32>,
    pub paragraphs: Vec<ParagraphOp>,
    /// A model rectangle that differs from the package one.
    pub geometry: Option<GeometryPx>,
    /// Text formatting the model changed; `None` when the package already
    /// holds exactly what the canvas shows (#3268).
    pub format: Option<TextFormat>,
    /// Shape fill the model changed; `None` leaves the source fill untouched
    /// (#4194).
    pub fill: Option<FillEdit>,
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
            shape.paragraphs.is_empty()
                && shape.geometry.is_none()
                && shape.format.is_none()
                && shape.fill.is_none()
        }) && self.tables.iter().all(|table| table.cells.is_empty())
    }
}

/// A shape the model added to a slide that already exists in the package
/// (#3268). The package has no XML for it, so the patch clones the nearest
/// source shape — its `p:nvSpPr`/`p:spPr`/`p:txBody` frame, its fill, borders
/// and effects — and writes the model's paragraphs and rectangle into the copy.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeInsert {
    /// Source shape index to clone, in the slide's `p:sp` document order.
    /// Retained as the fallback when `anchor_id` is absent.
    pub anchor: usize,
    /// Persisted `p:cNvPr/@id` of the shape to clone. Resolved before the
    /// positional anchor; a missing or duplicated id refuses the insert.
    pub anchor_id: Option<u32>,
    /// Write the clone after the anchor, or before it.
    pub after: bool,
    /// The model's paragraphs, one entry per line.
    pub paragraphs: Vec<String>,
    /// The rectangle the canvas shows; `None` keeps the anchor's rectangle.
    pub geometry: Option<GeometryPx>,
    /// The canvas formatting, written over the clone's own `a:rPr`/`a:pPr` so
    /// the new shape looks like the editor shows it.
    pub format: Option<TextFormat>,
    /// The canvas fill for a new shape; `None` keeps the cloned anchor fill.
    pub fill: Option<FillEdit>,
}

/// One shape the model removed from a slide.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeRemoval {
    /// Positional fallback in the slide's `p:sp` document order.
    pub shape: usize,
    /// Persisted `p:cNvPr/@id` when the source names one. Resolved first; a
    /// missing or duplicated id refuses the removal.
    pub shape_id: Option<u32>,
}

/// The shapes a model gained or lost.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ShapeStructure {
    pub inserted: Vec<ShapeInsert>,
    pub removed: Vec<ShapeRemoval>,
}

impl ShapeStructure {
    pub fn is_empty(&self) -> bool {
        self.inserted.is_empty() && self.removed.is_empty()
    }
}

/// One column of a rebuilt table grid. The `<a:gridCol w>` of `source` is
/// cloned; `None` duplicates the nearest resolved column (a new column starts
/// with the width of its neighbour, which is what PowerPoint inserts).
#[derive(Debug, Clone, PartialEq)]
pub struct TableColumnPlan {
    pub source: Option<usize>,
}

/// One cell of a rebuilt table grid: the source cell cloned for its fill,
/// border and font, plus the text the model holds.
#[derive(Debug, Clone, PartialEq)]
pub struct TableCellPlan {
    pub template_row: usize,
    pub template_column: usize,
    pub text: String,
    /// A new cell cloned from an ordinary row: clear old text, IDs and merge
    /// attributes while keeping the cloned styling (#4846).
    pub fresh: bool,
}

/// One row of a rebuilt table grid. The source row supplies the `<a:tr>`
/// attributes (height) even when the row itself is new.
#[derive(Debug, Clone, PartialEq)]
pub struct TableRowPlan {
    pub template_row: usize,
    pub cells: Vec<TableCellPlan>,
}

/// A table whose grid changed: the whole `<a:tblGrid>` and row list are rebuilt
/// from cloned source slots, so every surviving cell keeps its exact XML.
#[derive(Debug, Clone, PartialEq)]
pub struct TableGridPlan {
    pub columns: Vec<TableColumnPlan>,
    pub rows: Vec<TableRowPlan>,
}

/// One table to rebuild, addressed by its index in the slide's
/// `p:graphicFrame` table order.
#[derive(Debug, Clone, PartialEq)]
pub struct TableGridPatch {
    pub table: usize,
    pub grid: TableGridPlan,
}

/// One top-level `p:grpSp` translated by updating only its parent `a:off`
/// (#4847). Child offsets, extents, `a:chOff`/`a:chExt`, connector targets and
/// timing stay byte-identical.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupOffsetPatch {
    /// Persisted `p:cNvPr/@id` of the top-level group.
    pub group_id: u32,
    /// New parent `a:off` in EMU, already checked by the shared transform.
    pub new_off_emu: (i64, i64),
}

/// Every structural edit of one slide part — shapes added/removed and table
/// grids rebuilt (#3268). Text-level edits stay in [`SlidePatch`]; the two are
/// applied in one pass over the part, so shape indices never shift between them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SlideStructure {
    pub part: String,
    pub shapes: ShapeStructure,
    pub tables: Vec<TableGridPatch>,
    pub groups: Vec<GroupOffsetPatch>,
}

impl SlideStructure {
    pub fn is_empty(&self) -> bool {
        self.shapes.is_empty() && self.tables.is_empty() && self.groups.is_empty()
    }
}
