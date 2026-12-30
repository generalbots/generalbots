//! #3268 — what the PPTX preserve path did with the editor model.
//!
//! A save used to report only the fidelity (`preserved` / `regenerated`): the
//! caller could tell that the package was rebuilt, but not which edit forced
//! it, and a refused patch looked exactly like a clean one. The report below is
//! the typed counterpart: how many paragraphs were left byte-identical, how
//! many were re-emitted or inserted, and one machine code per edit the patch
//! could not express.
//!
//! The vocabulary mirrors `botdocs` (`preserved`, `re_emitted`, `warnings`, a
//! `warning_codes()` string) and `botsheet` (`PassthroughReport`), so the three
//! office apps answer the same question the same way.

use botooxml::formatted_range::FormattedRangeError;
use serde::{Deserialize, Serialize};

/// One typed reason the PPTX patch could not write an edit into the original
/// package. A warning is never a silent degradation: the caller must report it
/// and must keep the source package untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum PptxPatchWarning {
    /// The deck would end up with no slides, which PowerPoint cannot open.
    EmptyPresentation,
    /// A slide added by the editor needs package parts the surgery cannot
    /// create (an embedded image or a chart part).
    SlideAddUnsupported { slide: usize },
    /// The model holds speaker notes, the slide has no notes page, and the
    /// package ships no notes master: a notes page without one makes PowerPoint
    /// repair the deck.
    NotesMasterMissing { slide: usize },
    /// The notes page holds body shapes the model text cannot be mapped onto.
    NotesStructureChanged { slide: usize },
    /// A changed note paragraph has no `<a:t>` run to write into.
    NotesUnanchored { part: String, paragraph: usize },
    /// A new note paragraph has no source paragraph to borrow from.
    NotesInsertUnanchored { part: String },
    /// A shape the model added has no package shape to clone (the slide holds
    /// no ungrouped shape with a rectangle), or a matched shape is missing from
    /// the package. Writing it would have to invent XML.
    ShapeInsertUnanchored { slide: usize, shape: usize },
    /// The model gained content the patch path does not model (a picture, a
    /// table, a chart). Keeping the package would drop it silently.
    ElementAdded { slide: usize, kind: String },
    /// The editor removed content whose source XML the preserve path cannot
    /// safely delete without rebuilding the package.
    ElementRemoved { slide: usize, kind: String },
    /// A read-only unsupported target (SmartArt diagram, embedded object or
    /// unknown graphic) was edited, but the patch path cannot rewrite it.
    UnsupportedTargetEdited { slide: usize, kind: String },
    /// The shape lives inside a `p:grpSp`: its offsets are in group
    /// coordinates, so a model rectangle cannot be written into them.
    GroupedShapeGeometry { slide: usize, shape: usize },
    /// A changed text shape lives inside a `p:grpSp`: its text is addressed by
    /// group-relative position, which is ambiguous across grouped targets.
    GroupedShapeText { slide: usize, shape: usize },
    /// A changed paragraph carries an `a:fld` field: rewriting its `a:t` would
    /// destroy the field semantics instead of editing plain text.
    ParagraphFieldUnsupported { part: String, paragraph: usize },
    /// An explicit cross-run range selection could not be decoded (#4845).
    #[serde(rename = "invalid-encoding")]
    RunRangeInvalidEncoding { part: String, paragraph: usize },
    /// An explicit cross-run range selection exceeds the shared planner limit (#4845).
    #[serde(rename = "too-large")]
    RunRangeTooLarge { part: String, paragraph: usize },
    /// An explicit cross-run range selection targets a paragraph with no ordinary run (#4845).
    #[serde(rename = "no-runs")]
    RunRangeNoRuns { part: String, paragraph: usize },
    /// An explicit cross-run range selection names a source run that does not exist (#4845).
    #[serde(rename = "invalid-run-id")]
    RunRangeInvalidRunId { part: String, paragraph: usize },
    /// An explicit cross-run range selection spans more than two adjacent runs (#4845).
    #[serde(rename = "non-adjacent-runs")]
    RunRangeNonAdjacent { part: String, paragraph: usize },
    /// An explicit cross-run range selection offset lies outside the paragraph text (#4845).
    #[serde(rename = "selection-out-of-range")]
    RunRangeSelectionOutOfRange { part: String, paragraph: usize },
    /// An explicit cross-run range selection offset splits a UTF-16 surrogate pair (#4845).
    #[serde(rename = "split-surrogate")]
    RunRangeSplitSurrogate { part: String, paragraph: usize },
    /// An explicit cross-run range selection disagrees with the selected run boundaries (#4845).
    #[serde(rename = "run-mismatch")]
    RunRangeRunMismatch { part: String, paragraph: usize },
    /// An explicit cross-run range selection was made against a stale revision (#4845).
    #[serde(rename = "stale-revision")]
    RunRangeStaleRevision { part: String, paragraph: usize },
    /// An explicit cross-run range selection crosses an `a:fld` field (#4845).
    #[serde(rename = "protected-field")]
    RunRangeProtectedField { part: String, paragraph: usize },
    /// An explicit cross-run range selection crosses a hyperlink (#4845).
    #[serde(rename = "protected-link")]
    RunRangeProtectedLink { part: String, paragraph: usize },
    /// An explicit cross-run range selection crosses a line break (#4845).
    #[serde(rename = "protected-line-break")]
    RunRangeProtectedLineBreak { part: String, paragraph: usize },
    /// The model moved/resized a shape whose source has no readable `a:xfrm`,
    /// so the intended authored rectangle cannot be verified.
    ShapeGeometryMissing { slide: usize, shape: usize },
    /// A geometry value is non-finite or outside the EMU range.
    GeometryOutOfRange { part: String, shape: usize },
    /// The notes target is missing, shared or has a broken backlink or an
    /// unexpected placeholder; creating a guessed page is not allowed.
    NotesTargetInvalid { slide: usize, reason: String },
    /// A slide has duplicate `p:cNvPr/@id` values, so a shape identity cannot
    /// be resolved unambiguously.
    ShapeIdentityAmbiguous { slide: usize, shape: usize },
    /// Group nesting is malformed or cannot be resolved, so group membership
    /// is not safe to edit.
    GroupStructureUnresolved { slide: usize },
    /// A reference fingerprint (layout ancestry, theme, timing targets,
    /// transitions, chart links or media) changed after the patch.
    ReferenceFingerprintChanged { slide: usize, kind: String },
    /// A slide reorder would change the meaning of sections, custom shows or
    /// internal slide links whose targets cannot be verified.
    SlideOrderBlocked { slide: usize },
    /// The paragraph changed but has no `<a:t>` run (an equation, a field, an
    /// empty placeholder); writing here would have to guess.
    ParagraphUnanchored { part: String, paragraph: usize },
    /// A changed paragraph spans multiple runs. The editor model has only
    /// plain text, so flattening it into the first run would lose run-level
    /// formatting; refuse the save instead.
    RunFormattingUnsupported { part: String, paragraph: usize },
    /// The model changed a formatting field this shape holds differently
    /// across its runs (or paragraphs), so one element-level value cannot be
    /// written without flattening the author's variation.
    FormattingUnsupported { part: String, attribute: String },
    /// A new paragraph has no source paragraph to borrow its formatting from.
    ParagraphInsertUnanchored { part: String },
    /// The model's table grid cannot be rebuilt: an empty or ragged grid, or no
    /// cell slot to clone. Writing it would land cells in the wrong place.
    TableStructureChanged { slide: usize, table: usize },
    /// The table carries `gridSpan`/`rowSpan`/`hMerge`/`vMerge` cells, so a
    /// rebuilt grid would break the merge.
    TableGridMerged { slide: usize, table: usize },
    /// The table cell changed but has no `<a:t>` run to write into.
    TableCellUnanchored {
        slide: usize,
        table: usize,
        row: usize,
        column: usize,
    },
    /// The model moved, resized, rotated, cropped or replaced a picture, which
    /// the preserve path cannot patch without rewriting the picture XML (#4194).
    PictureTransformUnsupported { slide: usize, picture: usize },
    /// The model rotated a shape, which the preserve path cannot patch (#4194).
    ShapeRotationUnsupported { slide: usize, shape: usize },
    /// The model changed a shape fill, but the source shape has no writable
    /// `p:spPr` to receive the `a:solidFill`/`a:noFill` edit (#4194).
    ShapeFillUnsupported { slide: usize, shape: usize },
    /// A slide delete/reorder could not be mapped one-to-one by stable source
    /// identity or unique content; writing would guess an owner (#4259).
    SlideIdentityAmbiguous { slide: usize },
    /// A slide delete would orphan or drop a resource still referenced by a
    /// surviving part (#4259).
    SlideDeleteBlocked { slide: usize },
    /// A shape/paragraph edit would break an animation target, build entry or
    /// paragraph range (#4260).
    AnimationDependencyUnsupported { slide: usize, shape: usize },
    /// A native chart/diagram/embedded-object graph in the source package is
    /// incomplete: the cached chart or fallback picture is not the native
    /// object (#4261).
    NativeGraphIncomplete { slide: usize, kind: String },
    /// A patch would change or drop a native chart/diagram graph's frame XML,
    /// relationship owner or graph part (#4261).
    NativeGraphChanged { slide: usize, kind: String },
    /// A linked chart edit names a binding the atomic chart/workbook planner
    /// cannot resolve to one worksheet cell per point (#4842).
    ChartBindingUnsupported { slide: usize, detail: String },
    /// Two charts assign incompatible values to the same embedded workbook
    /// cell, so neither edit can be published atomically (#4842).
    ChartBindingConflict { slide: usize, detail: String },
    /// A linked chart names an embedded workbook part that is absent from the
    /// package (#4842).
    ChartWorkbookMissing { slide: usize, part: String },
    /// The embedded workbook cell does not hold the cached value or the
    /// requested value, so the pair cannot be verified (#4842).
    ChartCellMismatch { slide: usize, detail: String },
    /// A chart inserted into an existing slide has data the shared column
    /// chart builder refuses (unsupported family, mismatched lengths or
    /// over-limit input) (#4843).
    ChartInsertUnsupported { slide: usize, detail: String },
    /// #4186 — an unsupported video/audio/embedded object stays untouched in
    /// the preserved source package (or blocks a lossy rebuild).
    UnsupportedMediaPreserved { slide: usize, kind: String },
}

impl PptxPatchWarning {
    /// Stable machine-readable label (response, export headers, logs).
    pub fn code(&self) -> &'static str {
        match self {
            Self::EmptyPresentation => "empty_presentation",
            Self::SlideAddUnsupported { .. } => "slide_add_unsupported",
            Self::NotesMasterMissing { .. } => "notes_master_missing",
            Self::NotesStructureChanged { .. } => "notes_structure_changed",
            Self::NotesUnanchored { .. } => "notes_unanchored",
            Self::NotesInsertUnanchored { .. } => "notes_insert_unanchored",
            Self::ShapeInsertUnanchored { .. } => "shape_insert_unanchored",
            Self::ElementAdded { .. } => "element_added",
            Self::ElementRemoved { .. } => "element_removed",
            Self::UnsupportedTargetEdited { .. } => "unsupported_target_edited",
            Self::GroupedShapeGeometry { .. } => "grouped_shape_geometry",
            Self::GroupedShapeText { .. } => "grouped_shape_text",
            Self::ParagraphFieldUnsupported { .. } => "paragraph_field_unsupported",
            Self::RunRangeInvalidEncoding { .. } => "invalid-encoding",
            Self::RunRangeTooLarge { .. } => "too-large",
            Self::RunRangeNoRuns { .. } => "no-runs",
            Self::RunRangeInvalidRunId { .. } => "invalid-run-id",
            Self::RunRangeNonAdjacent { .. } => "non-adjacent-runs",
            Self::RunRangeSelectionOutOfRange { .. } => "selection-out-of-range",
            Self::RunRangeSplitSurrogate { .. } => "split-surrogate",
            Self::RunRangeRunMismatch { .. } => "run-mismatch",
            Self::RunRangeStaleRevision { .. } => "stale-revision",
            Self::RunRangeProtectedField { .. } => "protected-field",
            Self::RunRangeProtectedLink { .. } => "protected-link",
            Self::RunRangeProtectedLineBreak { .. } => "protected-line-break",
            Self::ShapeGeometryMissing { .. } => "shape_geometry_missing",
            Self::GeometryOutOfRange { .. } => "geometry_out_of_range",
            Self::NotesTargetInvalid { .. } => "notes_target_invalid",
            Self::ShapeIdentityAmbiguous { .. } => "shape_identity_ambiguous",
            Self::GroupStructureUnresolved { .. } => "group_structure_unresolved",
            Self::ReferenceFingerprintChanged { .. } => "reference_fingerprint_changed",
            Self::SlideOrderBlocked { .. } => "slide_order_blocked",
            Self::ParagraphUnanchored { .. } => "paragraph_unanchored",
            Self::RunFormattingUnsupported { .. } => "run_formatting_unsupported",
            Self::FormattingUnsupported { .. } => "formatting_unsupported",
            Self::ParagraphInsertUnanchored { .. } => "paragraph_insert_unanchored",
            Self::TableStructureChanged { .. } => "table_structure_changed",
            Self::TableGridMerged { .. } => "table_grid_merged",
            Self::TableCellUnanchored { .. } => "table_cell_unanchored",
            Self::PictureTransformUnsupported { .. } => "picture_transform_unsupported",
            Self::ShapeRotationUnsupported { .. } => "shape_rotation_unsupported",
            Self::ShapeFillUnsupported { .. } => "shape_fill_unsupported",
            Self::SlideIdentityAmbiguous { .. } => "slide_identity_ambiguous",
            Self::SlideDeleteBlocked { .. } => "slide_delete_blocked",
            Self::AnimationDependencyUnsupported { .. } => "animation_dependency_unsupported",
            Self::NativeGraphIncomplete { .. } => "native_graph_incomplete",
            Self::NativeGraphChanged { .. } => "native_graph_changed",
            Self::ChartBindingUnsupported { .. } => "chart_binding_unsupported",
            Self::ChartBindingConflict { .. } => "chart_binding_conflict",
            Self::ChartWorkbookMissing { .. } => "chart_workbook_missing",
            Self::ChartCellMismatch { .. } => "chart_cell_mismatch",
            Self::ChartInsertUnsupported { .. } => "chart_insert_unsupported",
            Self::UnsupportedMediaPreserved { .. } => "unsupported_media_preserved",
        }
    }

    /// Maps a refusal from the shared `replace_formatted_range` rule to its
    /// specific warning so native and WASM refusal codes agree (#4845).
    pub fn run_range(part: String, paragraph: usize, error: FormattedRangeError) -> Self {
        match error {
            FormattedRangeError::InvalidEncoding => {
                Self::RunRangeInvalidEncoding { part, paragraph }
            }
            FormattedRangeError::TooLarge => Self::RunRangeTooLarge { part, paragraph },
            FormattedRangeError::NoRuns => Self::RunRangeNoRuns { part, paragraph },
            FormattedRangeError::InvalidRunId => Self::RunRangeInvalidRunId { part, paragraph },
            FormattedRangeError::NonAdjacentRuns => Self::RunRangeNonAdjacent { part, paragraph },
            FormattedRangeError::SelectionOutOfRange => {
                Self::RunRangeSelectionOutOfRange { part, paragraph }
            }
            FormattedRangeError::SplitSurrogate => Self::RunRangeSplitSurrogate { part, paragraph },
            FormattedRangeError::RunMismatch => Self::RunRangeRunMismatch { part, paragraph },
            FormattedRangeError::StaleRevision => Self::RunRangeStaleRevision { part, paragraph },
            FormattedRangeError::ProtectedField => Self::RunRangeProtectedField { part, paragraph },
            FormattedRangeError::ProtectedLink => Self::RunRangeProtectedLink { part, paragraph },
            FormattedRangeError::ProtectedLineBreak => {
                Self::RunRangeProtectedLineBreak { part, paragraph }
            }
        }
    }
}

/// What a preserve attempt did with the modelled paragraphs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PptxPatchReport {
    /// Slide and notes parts whose XML was rewritten, plus every slide part the
    /// save added or removed (a pure slide reorder counts as one).
    pub slides_patched: usize,
    /// Modelled paragraphs (a shape paragraph or a table cell) left
    /// byte-identical to the source because the model did not change them.
    pub preserved: usize,
    /// Modelled paragraphs rewritten or inserted into their `<a:p>`.
    pub re_emitted: usize,
    /// Edits the patch refused to write. Any entry here means the source
    /// package was left untouched (#3268).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<PptxPatchWarning>,
}

impl PptxPatchReport {
    /// An empty report: nothing modelled, nothing patched.
    pub fn new() -> Self {
        Self::default()
    }

    /// A refused patch: nothing was written, the reason travels as a warning.
    pub fn refused(warning: PptxPatchWarning) -> Self {
        Self {
            slides_patched: 0,
            preserved: 0,
            re_emitted: 0,
            warnings: vec![warning],
        }
    }

    /// Records one paragraph kept byte-identical to the source.
    pub fn preserve_paragraph(&mut self) {
        self.preserved = self.preserved.saturating_add(1);
    }

    /// Records one paragraph rewritten or inserted.
    pub fn reemit_paragraph(&mut self) {
        self.re_emitted = self.re_emitted.saturating_add(1);
    }

    /// Records one patched slide part.
    pub fn patched_slide(&mut self) {
        self.slides_patched = self.slides_patched.saturating_add(1);
    }

    /// Records a typed refusal. The first refusal is the one that stops the
    /// patch; later ones are still kept so a client can see every edit that is
    /// not represented in the package.
    pub fn warn(&mut self, warning: PptxPatchWarning) {
        self.warnings.push(warning);
    }

    /// True when the patch refused the edit and the package must not be
    /// rewritten.
    pub fn is_refused(&self) -> bool {
        !self.warnings.is_empty()
    }

    /// Comma-separated machine codes, for logs and the export headers.
    pub fn warning_codes(&self) -> String {
        self.warnings
            .iter()
            .map(PptxPatchWarning::code)
            .collect::<Vec<_>>()
            .join(",")
    }

    /// Machine-built sentence naming the counts; the UI shows it verbatim.
    pub fn summary(&self) -> String {
        format!(
            "{} paragraph(s) preserved, {} re-emitted, {} warning(s)",
            self.preserved,
            self.re_emitted,
            self.warnings.len()
        )
    }
}
