//! Plan the shapes one slide gained, lost or edited (#3268).
//!
//! Import builds one editor element per `p:sp`, so the two lists line up when
//! nothing structural happened. A shape added or deleted shifts that positional
//! agreement, so the planner aligns the two lists by text first
//! ([`align_entries`]): matched shapes keep the in-place text/rectangle/
//! formatting patch, a shape only the model has is inserted as a clone of its
//! neighbour, and a shape only the package has is dropped.
//!
//! Refused: a new shape on a slide with no ungrouped shape to clone (there is no
//! XML to derive, and a group's offsets are group coordinates).

use crate::ooxml::format::diff;
use crate::ooxml::paragraphs::plan_shape;
use crate::ooxml::plan::{
    extent_px, GeometryPx, ShapeInsert, ShapePatch, ShapeStructure, EMU_PER_PX,
};
use crate::ooxml::scan::Shape;
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::alignment::align_entries;
use super::model::{ModelShape, ModelSlide};
use super::planning::rotation_differs;
use super::source::SourceSlide;

/// The in-place patches and the structural edits of one slide's shapes.
#[derive(Debug, Default, PartialEq)]
pub struct PlannedShapes {
    pub patches: Vec<ShapePatch>,
    pub structure: ShapeStructure,
}

/// Plans every shape of a slide, or `None` when an edit cannot be written (the
/// warning is already in the report).
pub fn plan_shapes(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<PlannedShapes> {
    let (mapping, removed) =
        align_entries(&source_keys(&source.shapes), &model_keys(&model.shapes));
    let mut patches = Vec::new();
    let mut inserted = Vec::new();

    for (model_index, model_shape) in model.shapes.iter().enumerate() {
        let Some(source_index) = mapping.get(model_index).copied().flatten() else {
            let Some(anchor) = insert_anchor(&mapping, model_index, &source.shapes) else {
                report.warn(PptxPatchWarning::ShapeInsertUnanchored {
                    slide: index,
                    shape: model_index,
                });
                return None;
            };
            // The clone carries the anchor's `a:xfrm/@rot`; an inserted shape
            // can only be written when its rotation matches that anchor.
            let anchor_rotation = source
                .shapes
                .get(anchor.index)
                .map(|shape| shape.rotation)
                .unwrap_or(0.0);
            if rotation_differs(anchor_rotation, model_shape.rotation) {
                report.warn(PptxPatchWarning::ShapeRotationUnsupported {
                    slide: index,
                    shape: model_index,
                });
                return None;
            }
            report.re_emitted = report.re_emitted.saturating_add(model_shape.paragraphs.len());
            inserted.push(ShapeInsert {
                anchor: anchor.index,
                after: anchor.after,
                paragraphs: model_shape.paragraphs.clone(),
                geometry: Some(model_shape.rect),
                format: Some(model_shape.format.clone()),
            });
            continue;
        };
        let Some(source_shape) = source.shapes.get(source_index) else {
            report.warn(PptxPatchWarning::ShapeInsertUnanchored {
                slide: index,
                shape: model_index,
            });
            return None;
        };
        if rotation_differs(source_shape.rotation, model_shape.rotation) {
            report.warn(PptxPatchWarning::ShapeRotationUnsupported {
                slide: index,
                shape: model_index,
            });
            return None;
        }
        let plan = plan_shape(source_shape, &model_shape.paragraphs);
        if let Some(paragraph) = plan.unanchored {
            report.warn(PptxPatchWarning::ParagraphUnanchored {
                part: source.part.clone(),
                paragraph,
            });
            return None;
        }
        if let Some(paragraph) = plan.run_formatting_unsupported {
            report.warn(PptxPatchWarning::RunFormattingUnsupported {
                part: source.part.clone(),
                paragraph,
            });
            return None;
        }
        if plan.insert_unanchored {
            report.warn(PptxPatchWarning::ParagraphInsertUnanchored {
                part: source.part.clone(),
            });
            return None;
        }
        report.preserved = report.preserved.saturating_add(plan.preserved);
        report.re_emitted = report.re_emitted.saturating_add(plan.re_emitted);

        let geometry = moved_geometry(index, source_index, source_shape, model_shape, report)?;
        // #3268 — a formatting-only edit (bold, size, colour, font, alignment)
        // is not a rewrite: the run text stays and only the `a:rPr`/`a:pPr`
        // elements the user changed are patched. A value the shape holds
        // differently across its runs is refused instead of flattened.
        let format_diff = diff(&source_shape.format, &model_shape.format);
        if let Some(attribute) = format_diff.problem {
            report.warn(PptxPatchWarning::FormattingUnsupported {
                part: source.part.clone(),
                attribute: attribute.to_string(),
            });
            return None;
        }
        if !plan.ops.is_empty() || geometry.is_some() || format_diff.changed {
            patches.push(ShapePatch {
                shape: source_index,
                paragraphs: plan.ops,
                geometry,
                format: format_diff.changed.then(|| model_shape.format.clone()),
            });
        }
    }

    Some(PlannedShapes {
        patches,
        structure: ShapeStructure {
            inserted,
            removed,
        },
    })
}

/// Where a new shape is cloned from: the nearest ungrouped neighbouring shape,
/// because a clone placed next to a `p:grpSp` child would be written in group
/// coordinates.
struct Anchor {
    index: usize,
    after: bool,
}

fn insert_anchor(
    mapping: &[Option<usize>],
    model_index: usize,
    shapes: &[Shape],
) -> Option<Anchor> {
    let usable = |source_index: &usize| {
        shapes
            .get(*source_index)
            .is_some_and(|shape| !shape.grouped && shape.geometry.is_some())
    };
    if let Some(index) = mapping
        .get(..model_index)
        .unwrap_or_default()
        .iter()
        .rev()
        .flatten()
        .copied()
        .find(usable)
    {
        return Some(Anchor { index, after: true });
    }
    if let Some(index) = mapping
        .get(model_index.saturating_add(1)..)
        .unwrap_or_default()
        .iter()
        .flatten()
        .copied()
        .find(usable)
    {
        return Some(Anchor { index, after: false });
    }
    // Every neighbour is new (or grouped): clone the first shape that can lend
    // its frame. It may be one the model drops, which is fine — the clone is
    // written before the drop in the same pass.
    shapes
        .iter()
        .position(|shape| !shape.grouped && shape.geometry.is_some())
        .map(|index| Anchor { index, after: true })
}

/// The rectangle to write, when the model moved or resized the shape. A shape
/// inside a `p:grpSp` is refused: its offsets are group coordinates.
fn moved_geometry(
    index: usize,
    shape_index: usize,
    source_shape: &Shape,
    model_shape: &ModelShape,
    report: &mut PptxPatchReport,
) -> Option<Option<GeometryPx>> {
    let Some(source_rect) = model_rect(source_shape) else {
        // No readable rectangle in the package: leave it alone.
        return Some(None);
    };
    if !model_shape.rect.differs_from(&source_rect) {
        return Some(None);
    }
    if source_shape.grouped {
        report.warn(PptxPatchWarning::GroupedShapeGeometry {
            slide: index,
            shape: shape_index,
        });
        return None;
    }
    Some(Some(model_shape.rect))
}

/// The rectangle as import reports it, so an untouched deck is never seen as a
/// resized one. Text keeps the importer's default room; every other shape keeps
/// its authored extent, with only a zero one lifted to a hairline (#3812).
fn model_rect(shape: &Shape) -> Option<GeometryPx> {
    let geometry = shape.geometry.as_ref()?;
    let (x, y, cx, cy) = geometry.emu;
    Some(GeometryPx {
        x: px(x),
        y: px(y),
        width: extent_px(cx),
        height: extent_px(cy),
    })
}

fn px(value: i64) -> f64 {
    value as f64 / EMU_PER_PX
}

/// The alignment key of a package shape: its visible paragraphs.
fn source_keys(shapes: &[Shape]) -> Vec<String> {
    shapes
        .iter()
        .map(|shape| {
            shape
                .paragraphs
                .iter()
                .map(|paragraph| paragraph.text.trim())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}

/// The same key for a model shape.
fn model_keys(shapes: &[ModelShape]) -> Vec<String> {
    shapes
        .iter()
        .map(|shape| {
            shape
                .paragraphs
                .iter()
                .map(|line| line.trim())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .collect()
}
