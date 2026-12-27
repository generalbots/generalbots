//! Per-slide patch planning (#3268).
//!
//! `plan_slide` compares one source slide with the model and returns the parts
//! that need rewriting — the slide itself (text, rectangles, table cells, shapes
//! added/removed, table grids rebuilt) and, when the speaker notes changed, its
//! notes page. Every edit it cannot express is a typed
//! [`PptxPatchWarning`] in the report and a `None` result, so a caller never has
//! to guess why a save was refused.

use crate::ooxml::notes::plan_notes;
use crate::ooxml::plan::{SlidePatch, SlideStructure};
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::column_chart::{
    build_column_chart, ColumnChartGeometry, ColumnChartInput, ColumnChartSeriesInput,
};
use super::model::{ModelChart, ModelSlide};
use super::shape_plan::plan_shapes;
use super::source::SourceSlide;
use super::table_plan::plan_tables;

/// Everything one matched slide needs: in-place text patches and the structural
/// edits (shapes added/removed, table grids rebuilt).
#[derive(Debug, Default)]
pub struct SlideEdits {
    pub patches: Vec<SlidePatch>,
    pub structure: Option<SlideStructure>,
    /// Native chart elements the editor added to an existing slide (#4843).
    pub added_charts: Vec<ModelChart>,
}

/// Plans one slide. `None` means the edit was refused (the warning is already
/// in the report).
pub fn plan_slide(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<SlideEdits> {
    // Content the patch path does not model. More of it in the model than in
    // the package means the editor added something the package cannot hold.
    // (Fewer is not checked: import does not model charts at all and tables only
    // as `TableData`, so "the model has none" cannot be told apart from "the
    // user deleted them" — the package keeps them, as it always has.)
    if let Some(kind) = added_kind(source, model) {
        report.warn(PptxPatchWarning::ElementAdded { slide: index, kind });
        return None;
    }
    if let Some(kind) = removed_kind(source, model) {
        report.warn(PptxPatchWarning::ElementRemoved { slide: index, kind });
        return None;
    }
    if model.other.len() > source.graphic_frames {
        if let Some(kind) = model.other.first() {
            report.warn(PptxPatchWarning::ElementAdded {
                slide: index,
                kind: kind.clone(),
            });
            return None;
        }
    }
    // #4194 — picture geometry/rotation is outside the positional shape patch;
    // a moved, resized or rotated picture must not be reported as preserved.
    let picture_count = source
        .picture_frames
        .len()
        .min(model.picture_frames.len());
    if let Some(picture) = (0..picture_count).find(|index| {
        let index = *index;
        model.picture_frames[index].differs_from(&source.picture_frames[index])
            || rotation_differs(
                source.picture_rotations.get(index).copied().unwrap_or(0.0),
                model.picture_rotations.get(index).copied().unwrap_or(0.0),
            )
    }) {
        report.warn(PptxPatchWarning::PictureTransformUnsupported {
            slide: index,
            picture,
        });
        return None;
    }
    // Tables and charts are graphic frames: their rotation is not rewritten by
    // the in-place cell patch or the slide rebuilder.
    if let Some(table) = source
        .tables
        .iter()
        .zip(model.table_rotations.iter())
        .position(|(source_table, model_rotation)| {
            rotation_differs(source_table.rotation, *model_rotation)
        })
    {
        report.warn(PptxPatchWarning::ShapeRotationUnsupported {
            slide: index,
            shape: table,
        });
        return None;
    }
    if let Some(chart) = source
        .chart_rotations
        .iter()
        .zip(model.chart_rotations.iter())
        .position(|(source_rotation, model_rotation)| {
            rotation_differs(*source_rotation, *model_rotation)
        })
    {
        report.warn(PptxPatchWarning::ShapeRotationUnsupported {
            slide: index,
            shape: chart,
        });
        return None;
    }

    let added_charts = plan_added_charts(index, source, model, report)?;
    let shapes = plan_shapes(index, source, model, report)?;
    let tables = plan_tables(index, source, model, report)?;

    // #4260 — a structural edit must not silently detach timing references or
    // split paragraph ranges. Text rewrites inside the same paragraphs are safe.
    for removed in &shapes.structure.removed {
        let shape_index = removed.shape;
        let id = removed
            .shape_id
            .or_else(|| source.shapes.get(shape_index).and_then(|shape| shape.id));
        if let Some(id) = id {
            if source.timing.dependency_summary(id).referenced {
                report.warn(PptxPatchWarning::AnimationDependencyUnsupported {
                    slide: index,
                    shape: shape_index,
                });
                return None;
            }
        }
    }
    for patch in &shapes.patches {
        let changes_paragraph_count = patch.paragraphs.iter().any(|op| {
            matches!(
                op,
                crate::ooxml::ParagraphOp::Remove { .. }
                    | crate::ooxml::ParagraphOp::Insert { .. }
            )
        });
        if !changes_paragraph_count {
            continue;
        }
        let shape_id = source.shapes.get(patch.shape).and_then(|shape| shape.id);
        if let Some(id) = shape_id {
            if source.timing.paragraph_edit_forbidden(id) {
                report.warn(PptxPatchWarning::AnimationDependencyUnsupported {
                    slide: index,
                    shape: patch.shape,
                });
                return None;
            }
        }
    }
    let slide_patch = SlidePatch {
        part: source.part.clone(),
        shapes: shapes.patches,
        tables: tables.patches,
    };
    let structure = SlideStructure {
        part: source.part.clone(),
        shapes: shapes.structure,
        tables: tables.grids,
        groups: shapes.groups,
    };
    if (!slide_patch.is_empty() || !structure.is_empty()) {
        if let Some(issue) = &source.timing.shape_identity_issue {
            report.warn(PptxPatchWarning::ShapeIdentityAmbiguous {
                slide: index,
                shape: issue.warning_shape(),
            });
            return None;
        }
    }
    let mut edits = SlideEdits::default();
    if !slide_patch.is_empty() {
        edits.patches.push(slide_patch);
    }
    if !structure.is_empty() {
        edits.structure = Some(structure);
    }
    edits.added_charts = added_charts;
    if let Some(notes_patch) = plan_notes_edit(index, source, model, report)? {
        edits.patches.push(notes_patch);
    }
    Some(edits)
}

/// A rotation edit the preserve path cannot write. A non-finite model value is
/// treated as an edit (and will be refused) instead of comparing false.
pub(super) fn rotation_differs(source: f64, model: f64) -> bool {
    !model.is_finite() || (source - model).abs() > 0.01
}

/// The first kind of unmodelled content the model holds more of than the
/// package.
fn added_kind(source: &SourceSlide, model: &ModelSlide) -> Option<String> {
    // A chart element with structured data is planned by `plan_added_charts`
    // (#4843); only a chart the model cannot represent stays unmodelled.
    let unmodelled_chart_added = model.charts > model.chart_elements.len();
    let checks = [
        (model.pictures > source.pictures, "picture"),
        (model.charts > source.charts && unmodelled_chart_added, "chart"),
        (model.tables.len() > source.tables.len(), "table"),
    ];
    checks
        .iter()
        .find(|(added, _)| *added)
        .map(|(_, kind)| (*kind).to_string())
}

/// Charts the model added to an existing slide, in document order. Imported
/// charts come first; elements appended by the editor follow them and become
/// native chart parts + slide frames (#4843). A chart without structured data
/// or valid geometry stays a typed refusal instead of writing a dangling part.
fn plan_added_charts(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<Vec<ModelChart>> {
    let added = model.chart_elements.len().saturating_sub(source.charts);
    if added == 0 {
        return Some(Vec::new());
    }
    let mut planned = Vec::with_capacity(added);
    for (offset, chart) in model
        .chart_elements
        .iter()
        .skip(source.charts)
        .enumerate()
    {
        let Some(data) = chart.data.as_ref() else {
            report.warn(PptxPatchWarning::ElementAdded {
                slide: index,
                kind: "chart".to_string(),
            });
            return None;
        };
        if !chart.rect.is_finite()
            || chart.rect.emu_values().is_none()
            || !chart.rotation.is_finite()
        {
            report.warn(PptxPatchWarning::GeometryOutOfRange {
                part: source.part.clone(),
                shape: source.charts.saturating_add(offset),
            });
            return None;
        }
        let input = ColumnChartInput {
            chart_type: data.chart_type.clone(),
            title: chart.title.clone().unwrap_or_default(),
            categories: data.labels.clone(),
            series: data
                .datasets
                .iter()
                .map(|dataset| ColumnChartSeriesInput {
                    name: dataset.label.clone(),
                    values: dataset.data.clone(),
                })
                .collect(),
            geometry: ColumnChartGeometry {
                x: chart.rect.x,
                y: chart.rect.y,
                width: chart.rect.width,
                height: chart.rect.height,
                rotation: chart.rotation,
            },
        };
        if let Err(diagnostic) = build_column_chart(&input) {
            report.warn(PptxPatchWarning::ChartInsertUnsupported {
                slide: index,
                detail: format!("{}: {}", diagnostic.code(), diagnostic.message()),
            });
            return None;
        }
        planned.push(chart.clone());
    }
    Some(planned)
}

/// The preserve path has no safe deletion operation for native media. Keep
/// the source package untouched instead of reporting a successful patch while
/// the deleted object remains in the original PPTX.
fn removed_kind(source: &SourceSlide, model: &ModelSlide) -> Option<String> {
    // A chart frame whose relationship/part is missing imports as an
    // "unsupported" read-only placeholder instead of a chart. That placeholder
    // still accounts for the source chart frame, so an untouched deck must not
    // be reported as having deleted its chart (#4188). Other unmodelled frames
    // (SmartArt diagrams, OLE objects) consume the remaining placeholders.
    let non_chart_frames = source.graphic_frames.saturating_sub(source.charts);
    let unmodelled_chart_placeholders = model.other.len().saturating_sub(non_chart_frames);
    let accounted_charts = model.charts.saturating_add(unmodelled_chart_placeholders);
    let checks = [
        (model.pictures < source.pictures, "picture"),
        (accounted_charts < source.charts, "chart"),
    ];
    checks
        .iter()
        .find(|(removed, _)| *removed)
        .map(|(_, kind)| (*kind).to_string())
}

/// The notes page patch, when the model's speaker notes changed (#3268).
///
/// `Ok(None)`-style tri-state: `None` from the outer `Option` is a refusal,
/// `Some(None)` means the notes are unchanged.
fn plan_notes_edit(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<Option<SlidePatch>> {
    let model_notes: Vec<String> = model.notes.iter().map(|line| line.trim().to_string()).collect();
    match &source.notes {
        Some(notes) => {
            if notes.paragraphs == model_notes {
                // Nothing to write: count the notes as preserved paragraphs.
                report.preserved = report.preserved.saturating_add(notes.paragraphs.len());
                return Some(None);
            }
            if let Some(reason) = &notes.invalid {
                report.warn(PptxPatchWarning::NotesTargetInvalid {
                    slide: index,
                    reason: reason.clone(),
                });
                return None;
            }
            let plan = plan_notes(&notes.body, &model_notes);
            if plan.structure_mismatch {
                report.warn(PptxPatchWarning::NotesStructureChanged { slide: index });
                return None;
            }
            if let Some(paragraph) = plan.unanchored {
                report.warn(PptxPatchWarning::NotesUnanchored {
                    part: notes.part.clone(),
                    paragraph,
                });
                return None;
            }
            if let Some(paragraph) = plan.field_unsupported {
                report.warn(PptxPatchWarning::ParagraphFieldUnsupported {
                    part: notes.part.clone(),
                    paragraph,
                });
                return None;
            }
            if let Some(paragraph) = plan.run_formatting_unsupported {
                report.warn(PptxPatchWarning::RunFormattingUnsupported {
                    part: notes.part.clone(),
                    paragraph,
                });
                return None;
            }
            if plan.insert_unanchored {
                report.warn(PptxPatchWarning::NotesInsertUnanchored {
                    part: notes.part.clone(),
                });
                return None;
            }
            report.preserved = report.preserved.saturating_add(plan.preserved);
            report.re_emitted = report.re_emitted.saturating_add(plan.re_emitted);
            if plan.shapes.is_empty() {
                return Some(None);
            }
            Some(Some(SlidePatch {
                part: notes.part.clone(),
                shapes: plan.shapes,
                tables: Vec::new(),
            }))
        }
        None if model_notes.is_empty() => Some(None),
        None => {
            // The model holds speaker text and the slide has no notes page: the
            // page itself is created by `preserve` (a part, its relationships
            // and its content type), so nothing is patched here.
            Some(None)
        }
    }
}
