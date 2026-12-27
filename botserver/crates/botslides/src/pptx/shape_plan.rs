//! Plan the shapes one slide gained, lost or edited (#3268).
//!
//! Import builds one editor element per `p:sp`, so the two lists line up when
//! nothing structural happened. A shape added or deleted shifts that positional
//! agreement, so the planner aligns the two lists by content and geometry
//! ([`align_shapes`]): matched shapes keep the in-place text/rectangle/
//! formatting patch, a shape only the model has is inserted as a clone of its
//! neighbour, and a shape only the package has is dropped.
//!
//! Refused: a matched shape missing from the package, or an edit that would
//! break an animation dependency. A new shape clones the nearest ungrouped
//! shape; when a slide holds only grouped shapes it is written as a fresh
//! top-level text box with its own nonvisual id (#4260).

use crate::ooxml::format::diff;
use crate::ooxml::paragraphs::{common_pairs, plan_shape};
use crate::ooxml::plan::{
    extent_px, GeometryPx, GroupOffsetPatch, ShapeInsert, ShapePatch, ShapeRemoval,
    ShapeStructure, EMU_PER_PX,
};
use crate::ooxml::scan::Shape;
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::model::{ModelShape, ModelSlide};
use super::planning::rotation_differs;
use super::source::SourceSlide;

/// The in-place patches and the structural edits of one slide's shapes.
#[derive(Debug, Default, PartialEq)]
pub struct PlannedShapes {
    pub patches: Vec<ShapePatch>,
    pub structure: ShapeStructure,
    pub groups: Vec<GroupOffsetPatch>,
}

/// Plans every shape of a slide, or `None` when an edit cannot be written (the
/// warning is already in the report).
pub fn plan_shapes(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<PlannedShapes> {
    let (mapping, removed) = align_shapes(&source.shapes, &model.shapes);
    let group_moves = super::group_move::plan_group_moves(index, source, model, &mapping, report)?;
    let removed: Vec<ShapeRemoval> = removed
        .into_iter()
        .map(|shape| ShapeRemoval { shape, shape_id: source.shapes.get(shape).and_then(|s| s.id) })
        .collect();
    let mut patches = Vec::new();
    let mut inserted = Vec::new();

    for (model_index, model_shape) in model.shapes.iter().enumerate() {
        let Some(source_index) = mapping.get(model_index).copied().flatten() else {
            let anchor = insert_anchor(&mapping, model_index, &source.shapes);
            let anchor_shape = anchor.as_ref().and_then(|anchor| source.shapes.get(anchor.index));
            let anchor_rotation = anchor_shape.map(|shape| shape.rotation).unwrap_or(0.0);
            if rotation_differs(anchor_rotation, model_shape.rotation) {
                report.warn(PptxPatchWarning::ShapeRotationUnsupported {
                    slide: index,
                    shape: model_index,
                });
                return None;
            }
            report.re_emitted = report.re_emitted.saturating_add(model_shape.paragraphs.len());
            inserted.push(ShapeInsert {
                anchor: anchor.as_ref().map(|anchor| anchor.index).unwrap_or(usize::MAX),
                anchor_id: anchor_shape.and_then(|shape| shape.id),
                after: anchor.map(|anchor| anchor.after).unwrap_or(true),
                paragraphs: model_shape.paragraphs.clone(),
                geometry: Some(model_shape.rect),
                format: Some(model_shape.format.clone()),
                fill: model_shape.fill_change.clone(),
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
        if model_shape.fill_change.is_some() && !source_shape.fill_writable {
            report.warn(PptxPatchWarning::ShapeFillUnsupported {
                slide: index,
                shape: model_index,
            });
            return None;
        }
        if rotation_differs(source_shape.rotation, model_shape.rotation) {
            report.warn(PptxPatchWarning::ShapeRotationUnsupported {
                slide: index,
                shape: model_index,
            });
            return None;
        }
        let plan = plan_shape(
            source_shape,
            &model_shape.paragraphs,
            model_shape.run_selection.clone(),
        );
        if let Some(paragraph) = plan.unanchored {
            report.warn(PptxPatchWarning::ParagraphUnanchored {
                part: source.part.clone(),
                paragraph,
            });
            return None;
        }
        if let Some(paragraph) = plan.field_unsupported {
            report.warn(PptxPatchWarning::ParagraphFieldUnsupported {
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

        let geometry = if group_moves.covered.contains(&source_index) {
            Some(None)
        } else {
            moved_geometry(
                index,
                source_index,
                &source.part,
                source_shape,
                model_shape,
                report,
            )?
        };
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
        if !plan.ops.is_empty()
            || geometry.is_some()
            || format_diff.changed
            || model_shape.fill_change.is_some()
        {
            patches.push(ShapePatch {
                shape: source_index,
                shape_id: source_shape.id,
                paragraphs: plan.ops,
                geometry,
                format: format_diff.changed.then(|| model_shape.format.clone()),
                fill: model_shape.fill_change.clone(),
            });
        }
    }

    Some(PlannedShapes {
        patches,
        structure: ShapeStructure {
            inserted,
            removed,
        },
        groups: group_moves.patches,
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
    part: &str,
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
    if !model_shape.rect.is_finite() || model_shape.rect.emu_values().is_none() {
        report.warn(PptxPatchWarning::GeometryOutOfRange {
            part: part.to_string(),
            shape: shape_index,
        });
        return None;
    }
    Some(Some(model_shape.rect))
}

/// The rectangle as import reports it, so an untouched deck is never seen as a
/// resized one. Text keeps the importer's default room; every other shape keeps
/// its authored extent, with only a zero one lifted to a hairline (#3812).
pub(super) fn model_rect(shape: &Shape) -> Option<GeometryPx> {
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

/// Matches source `p:sp` entries to model shapes. Exact text anchors are kept
/// first; inside a gap whose sizes differ, shapes are paired by content/geometry
/// similarity instead of blindly taking the first sibling. Two matching labels
/// in nested groups therefore keep their own ids/effects when a neighbouring
/// shape is added or one label is edited.
pub(super) fn align_shapes(source: &[Shape], model: &[ModelShape]) -> (Vec<Option<usize>>, Vec<usize>) {
    let source_texts = source_keys(source);
    let model_texts = model_keys(model);
    let source_refs: Vec<&str> = source_texts.iter().map(String::as_str).collect();
    let model_refs: Vec<&str> = model_texts.iter().map(String::as_str).collect();
    let anchors = common_pairs(&source_refs, &model_refs);
    let mut mapping: Vec<Option<usize>> = vec![None; model.len()];
    let mut paired: Vec<bool> = vec![false; source.len()];
    let mut source_cursor = 0usize;
    let mut model_cursor = 0usize;
    for (source_index, model_index) in anchors
        .iter()
        .copied()
        .chain(std::iter::once((source.len(), model.len())))
    {
        let source_gap: Vec<usize> = (source_cursor..source_index).collect();
        let model_gap: Vec<usize> = (model_cursor..model_index).collect();
        if !source_gap.is_empty() || !model_gap.is_empty() {
            let gap_pairs = pair_gap(source, model, &source_gap, &model_gap);
            for (source_pos, model_pos) in gap_pairs {
                if let (Some(slot), Some(flag)) =
                    (mapping.get_mut(model_pos), paired.get_mut(source_pos))
                {
                    *slot = Some(source_pos);
                    *flag = true;
                }
            }
        }
        if source_index < source.len() && model_index < model.len() {
            if let Some(slot) = mapping.get_mut(model_index) {
                *slot = Some(source_index);
            }
            if let Some(flag) = paired.get_mut(source_index) {
                *flag = true;
            }
        }
        source_cursor = source_index.saturating_add(1);
        model_cursor = model_index.saturating_add(1);
    }
    let removed = paired
        .iter()
        .enumerate()
        .filter(|(_, used)| !**used)
        .map(|(index, _)| index)
        .collect();
    (mapping, removed)
}

/// Pairs the source/model entries between two LCS anchors. Equal-size gaps keep
/// the positional contract (an edited entry keeps its slot); unequal gaps pick
/// content/geometry matches first and only fall back to positional pairing when
/// no similarity evidence exists.
fn pair_gap(
    source: &[Shape],
    model: &[ModelShape],
    source_gap: &[usize],
    model_gap: &[usize],
) -> Vec<(usize, usize)> {
    if source_gap.len() == model_gap.len() {
        return source_gap
            .iter()
            .copied()
            .zip(model_gap.iter().copied())
            .collect();
    }
    let n = source_gap.len();
    let m = model_gap.len();
    if n == 0 || m == 0 {
        return Vec::new();
    }
    let width = m.saturating_add(1);
    let mut table = vec![0i32; n.saturating_add(1).saturating_mul(width)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let mut best = table[(i + 1) * width + j].max(table[i * width + j + 1]);
            if let Some(score) = shape_match_score(source, model, source_gap[i], model_gap[j]) {
                let diagonal = score.saturating_add(table[(i + 1) * width + j + 1]);
                best = best.max(diagonal);
            }
            table[i * width + j] = best;
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < n && j < m {
        if let Some(score) = shape_match_score(source, model, source_gap[i], model_gap[j]) {
            if table[i * width + j] == score.saturating_add(table[(i + 1) * width + j + 1]) {
                pairs.push((source_gap[i], model_gap[j]));
                i = i.saturating_add(1);
                j = j.saturating_add(1);
                continue;
            }
        }
        if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i = i.saturating_add(1);
        } else {
            j = j.saturating_add(1);
        }
    }
    if pairs.is_empty() {
        // No content/geometry evidence: keep the legacy positional pairing
        // (shared prefix) so a wholesale retyped shape is still an edit.
        pairs.extend(
            source_gap
                .iter()
                .copied()
                .zip(model_gap.iter().copied()),
        );
    }
    pairs
}

fn shape_match_score(
    source: &[Shape],
    model: &[ModelShape],
    source_pos: usize,
    model_pos: usize,
) -> Option<i32> {
    let source_shape = source.get(source_pos)?;
    let model_shape = model.get(model_pos)?;
    let text_equal = source_text(source_shape) == model_text(model_shape);
    let geometry_close = model_rect(source_shape)
        .is_some_and(|rect| !rect.differs_from(&model_shape.rect));
    if !text_equal && !geometry_close {
        return None;
    }
    let mut score = 0i32;
    if text_equal {
        score = score.saturating_add(10);
    }
    if geometry_close {
        score = score.saturating_add(6);
    }
    if rotation_differs(source_shape.rotation, model_shape.rotation) {
        score = score.saturating_sub(1);
    } else {
        score = score.saturating_add(1);
    }
    Some(score)
}

/// The alignment key of a package shape: its visible paragraphs.
fn source_keys(shapes: &[Shape]) -> Vec<String> {
    shapes.iter().map(source_text).collect()
}

fn source_text(shape: &Shape) -> String {
    shape
        .paragraphs
        .iter()
        .map(|paragraph| paragraph.text.trim())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The same key for a model shape.
fn model_keys(shapes: &[ModelShape]) -> Vec<String> {
    shapes.iter().map(model_text).collect()
}

fn model_text(shape: &ModelShape) -> String {
    shape
        .paragraphs
        .iter()
        .map(|line| line.trim())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::test_support::{full_deck, model, shape, source_of, text_box};

    #[test]
    fn planned_shape_patches_carry_the_persisted_shape_id() {
        let body = text_box(10, 20, 400, 100, &["Body"], true).replace(
            "<p:sp><p:nvSpPr>",
            "<p:sp><p:nvSpPr><p:cNvPr id=\"42\" name=\"Box\"/>",
        );
        let original = full_deck(&[&body], &[None]);
        let source = source_of(&original);
        let slides = vec![model(vec![shape(
            &["Body edited"],
            (10.0, 20.0, 400.0, 100.0),
        )])];
        let mut report = PptxPatchReport::new();
        let planned = plan_shapes(0, &source.slides[0], &slides[0], &mut report)
            .expect("shape plan");
        assert_eq!(planned.patches.len(), 1);
        assert_eq!(planned.patches[0].shape_id, Some(42));
        assert_eq!(planned.patches[0].shape, 0);
    }
}
