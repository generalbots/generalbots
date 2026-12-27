//! Refusal reports and structural slide changes for the preserve path.

use crate::ooxml::FillEdit;
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::alignment::SlideAlignment;
use super::graph::GraphFailure;
use super::model::ModelSlide;
use super::preserve::PreservedPptx;
use super::source::SourceTexts;
use super::shape_plan::{align_shapes, model_rect};
use super::surgery::{inherited_layout, NewSlide, SlideChanges};

/// A picture or unsupported target edit the preserve planner cannot write.
/// These are detected against a fresh import of the original package so an
/// untouched deck still compares equal; any real change refuses instead of
/// silently keeping the stale element.
pub(super) fn unmodelled_target_warning(
    slide: usize,
    model: &ModelSlide,
    baseline: &ModelSlide,
) -> Option<PptxPatchWarning> {
    if model.pictures == baseline.pictures
        && model.picture_signatures != baseline.picture_signatures
    {
        let picture = model
            .picture_signatures
            .iter()
            .zip(baseline.picture_signatures.iter())
            .position(|(current, original)| current != original)
            .unwrap_or_default();
        return Some(PptxPatchWarning::PictureTransformUnsupported { slide, picture });
    }
    if model.other != baseline.other {
        if model.other.len() > baseline.other.len() {
            let kind = model
                .other
                .iter()
                .zip(baseline.other.iter())
                .find_map(|(current, original)| (current != original).then(|| current.clone()))
                .or_else(|| model.other.get(baseline.other.len()).cloned())
                .unwrap_or_else(|| "unsupported".to_string());
            return Some(PptxPatchWarning::ElementAdded { slide, kind });
        }
        if model.other.len() < baseline.other.len() {
            let kind = baseline
                .other
                .iter()
                .zip(model.other.iter())
                .find_map(|(original, current)| (original != current).then(|| original.clone()))
                .or_else(|| baseline.other.get(model.other.len()).cloned())
                .unwrap_or_else(|| "unsupported".to_string());
            return Some(PptxPatchWarning::ElementRemoved { slide, kind });
        }
        let kind = model
            .other
            .iter()
            .zip(baseline.other.iter())
            .find_map(|(current, original)| (current != original).then(|| current.clone()))
            .unwrap_or_else(|| "unsupported".to_string());
        return Some(PptxPatchWarning::UnsupportedTargetEdited { slide, kind });
    }
    if model.other_signatures != baseline.other_signatures {
        let index = model
            .other_signatures
            .iter()
            .zip(baseline.other_signatures.iter())
            .position(|(current, original)| current != original);
        let kind = index
            .and_then(|index| model.other.get(index).cloned())
            .or_else(|| model.other.first().cloned())
            .unwrap_or_else(|| "unsupported".to_string());
        return Some(PptxPatchWarning::UnsupportedTargetEdited { slide, kind });
    }
    None
}

/// Names the native graph that refused the save and writes nothing.
pub(super) fn refuse_graph(
    source: &SourceTexts,
    failure: GraphFailure,
    changed: bool,
    mut report: PptxPatchReport,
) -> PreservedPptx {
    let kind = failure.kind().to_string();
    let slide = source
        .slides
        .iter()
        .position(|slide| slide.part == failure.slide_part())
        .unwrap_or_default();
    log::warn!(
        "slides export: native {} graph on {} refused: {failure:?}",
        kind,
        failure.slide_part()
    );
    if changed {
        report.warn(PptxPatchWarning::NativeGraphChanged { slide, kind });
    } else {
        report.warn(PptxPatchWarning::NativeGraphIncomplete { slide, kind });
    }
    refused_from(report)
}

/// A refused patch writes nothing, so its counts are zero: only the warnings
/// describe what happened.
pub(super) fn refused_from(report: PptxPatchReport) -> PreservedPptx {
    PreservedPptx::Refused(PptxPatchReport {
        slides_patched: 0,
        preserved: 0,
        re_emitted: 0,
        warnings: report.warnings,
    })
}

/// Normalises completed import fields against a fresh import so inherited
/// typography, fill and geometry are not treated as local edits (#4198).
pub(super) fn normalise_model(
    original: &[u8],
    source: &SourceTexts,
    model: &[ModelSlide],
    alignment: &SlideAlignment,
    report: &mut PptxPatchReport,
) -> Result<Vec<ModelSlide>, ()> {
    // #4198 — import now completes placeholder typography/colour from the
    // master/layout chain so inherited text is legible. Those completed fields
    // are not local edits: comparing them against the slide's own XML would
    // rewrite an untouched deck and duplicate inherited formatting into every
    // placeholder run. Normalise the model against a fresh import of the same
    // package before planning, leaving real user overrides intact.
    let mut normalized = model.to_vec();
    if let Ok(baseline_presentation) = super::import::load_pptx(original) {
        let baseline = super::model::model_slides(&baseline_presentation);
        for (model_index, source_index) in &alignment.pairs {
            let (Some(model_slide), Some(baseline_slide), Some(source_slide)) = (
                normalized.get_mut(*model_index),
                baseline.get(*source_index),
                source.slides.get(*source_index),
            ) else {
                continue;
            };
            if let Some(warning) =
                unmodelled_target_warning(*model_index, model_slide, baseline_slide)
            {
                report.warn(warning);
                return Err(());
            }
            if baseline_slide.shapes.len() != source_slide.shapes.len() {
                continue;
            }
            let (mapping, _) = align_shapes(&source_slide.shapes, &model_slide.shapes);
            for (model_shape_index, source_shape_index) in mapping.iter().enumerate() {
                let Some(source_shape_index) = source_shape_index else {
                    // A shape added to an existing slide has no baseline shape
                    // to compare against: its canvas fill is its desired fill.
                    if let Some(shape) = model_slide.shapes.get_mut(model_shape_index) {
                        if shape.fill_change.is_none() {
                            if let Some(color) = shape.fill.clone() {
                                shape.fill_change = Some(FillEdit::Solid {
                                    color,
                                    opacity: shape.fill_opacity,
                                });
                            }
                        }
                    }
                    continue;
                };
                let (Some(shape), Some(imported), Some(source_shape)) = (
                    model_slide.shapes.get_mut(model_shape_index),
                    baseline_slide.shapes.get(*source_shape_index),
                    source_slide.shapes.get(*source_shape_index),
                ) else {
                    continue;
                };
                if source_shape.geometry.is_none() && shape.rect.differs_from(&imported.rect) {
                    report.warn(PptxPatchWarning::ShapeGeometryMissing {
                        slide: *model_index,
                        shape: model_shape_index,
                    });
                    return Err(());
                }
                // #4189 — import composes enclosing group transforms into the
                // visible rectangle/rotation. An untouched grouped shape still
                // matches the fresh import, so keep the source-local rectangle
                // for the preserve planner; a real visual edit differs from the
                // baseline and stays refused as a grouped-shape move.
                if source_shape.grouped
                    && !shape.rect.differs_from(&imported.rect)
                    && !super::planning::rotation_differs(imported.rotation, shape.rotation)
                {
                    if let Some(local_rect) = model_rect(source_shape) {
                        shape.rect = local_rect;
                    }
                    shape.rotation = source_shape.rotation;
                }
                let authored = source_shape.format.baseline();
                // A placeholder without its own xfrm inherits rotation from the
                // layout/master; that completed value is not a local edit and
                // must not be written into the slide or trigger a refusal.
                if source_shape.geometry.is_none() && shape.rotation == imported.rotation {
                    shape.rotation = source_shape.rotation;
                }
                if authored.bold.is_none() && shape.format.bold == imported.format.bold {
                    shape.format.bold = None;
                }
                if authored.italic.is_none() && shape.format.italic == imported.format.italic {
                    shape.format.italic = None;
                }
                if authored.size_px.is_none() && shape.format.size_px == imported.format.size_px {
                    shape.format.size_px = None;
                }
                if authored.color.is_none() && shape.format.color == imported.format.color {
                    shape.format.color = None;
                }
                if authored.font.is_none() && shape.format.font == imported.format.font {
                    shape.format.font = None;
                }
                if authored.align.is_none() && shape.format.align == imported.format.align {
                    shape.format.align = None;
                }
                // #4187 — bullets and RTL are also completed from the source
                // scan; keep an untouched package byte-identical while letting
                // a real toggle reach the pPr/bodyPr patch.
                if authored.bullet.is_none() && shape.format.bullet == imported.format.bullet {
                    shape.format.bullet = None;
                }
                if authored.rtl.is_none() && shape.format.rtl == imported.format.rtl {
                    shape.format.rtl = None;
                }
                // #4194 — compare the canvas fill against the fresh import of
                // the same package. Equal means the fill is untouched and must
                // stay byte-identical; a real colour/alpha change becomes a
                // typed `p:spPr` fill patch instead of being silently kept.
                if shape.fill == imported.fill && shape.fill_opacity == imported.fill_opacity {
                    shape.fill_change = None;
                } else {
                    shape.fill_change = Some(match shape.fill.as_deref() {
                        Some(color) => FillEdit::Solid {
                            color: color.to_string(),
                            opacity: shape.fill_opacity,
                        },
                        None => FillEdit::None,
                    });
                }
            }
        }
    }
    // Added slides have no source shapes to compare against; their canvas fill
    // is written into the freshly created shape parts.
    for index in &alignment.added {
        if let Some(slide) = normalized.get_mut(*index) {
            for shape in &mut slide.shapes {
                if shape.fill_change.is_none() {
                    if let Some(color) = shape.fill.clone() {
                        shape.fill_change = Some(FillEdit::Solid {
                            color,
                            opacity: shape.fill_opacity,
                        });
                    }
                }
            }
        }
    }
    Ok(normalized)
}

/// The structural change, or `None` when the slide list and its order are the
/// ones the package already has.
pub(super) fn build_changes<'a>(
    original: &[u8],
    source: &'a SourceTexts,
    model: &'a [ModelSlide],
    alignment: &SlideAlignment,
) -> Option<SlideChanges<'a>> {
    let order: Vec<Option<usize>> = alignment.order(model.len());
    let reordered = order
        .iter()
        .enumerate()
        .any(|(model_index, slot)| *slot != Some(model_index));
    if !alignment.is_structural() && !reordered {
        return None;
    }
    let removed: Vec<&str> = alignment
        .removed
        .iter()
        .filter_map(|index| source.slides.get(*index))
        .map(|slide| slide.part.as_str())
        .collect();
    let layout_from_slot = |model_index: usize| -> Option<String> {
        order
            .get(model_index)
            .and_then(|slot| *slot)
            .and_then(|source_index| source.slides.get(source_index))
            .and_then(|slide| inherited_layout(original, &slide.part))
    };
    let new_slides: Vec<NewSlide<'a>> = alignment
        .added
        .iter()
        .filter_map(|index| {
            model.get(*index).map(|slide| NewSlide {
                model_index: *index,
                xml: slide.part_xml.as_str(),
                // #4263 — follow the nearest surviving neighbour's layout, so
                // a slide added next to a B-master slide inherits B's layout
                // instead of the deck's first (A-master) layout.
                layout_target: (0..*index)
                    .rev()
                    .find_map(|slot| layout_from_slot(slot))
                    .or_else(|| {
                        ((*index + 1)..order.len()).find_map(|slot| layout_from_slot(slot))
                    })
                    .or_else(|| {
                        source
                            .slides
                            .iter()
                            .find_map(|slide| inherited_layout(original, &slide.part))
                    }),
            })
        })
        .collect();
    Some(SlideChanges {
        order: order
            .iter()
            .map(|slot| slot.and_then(|index| source.slides.get(index)).map(|slide| slide.part.as_str()))
            .collect(),
        new_slides,
        removed,
    })
}
