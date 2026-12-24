//! Refusal reports and structural slide changes for the preserve path.

use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::alignment::SlideAlignment;
use super::graph::GraphFailure;
use super::model::ModelSlide;
use super::preserve::PreservedPptx;
use super::source::SourceTexts;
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
