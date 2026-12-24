//! #2041/#3268 — preserve the original PPTX when the model was edited.
//!
//! Import used to throw the uploaded package away and export re-authored a
//! minimal deck, so opening a real `.pptx` and saving it lost theme, notes,
//! master layouts, charts and every effect the model does not represent.
//!
//! The import handler stores the original package next to the deck JSON. On
//! export this module aligns the source package with the model **slide by
//! slide and shape by shape**:
//!
//! * identical text and rectangle → the package is returned byte for byte;
//! * one paragraph retyped → only that `<a:p>` is rewritten;
//! * a paragraph added/removed → an LCS alignment rewrites, inserts or deletes
//!   only the paragraphs that changed (slide text and speaker notes alike);
//! * a text box moved/resized → only `a:off`/`a:ext` of that shape change;
//! * a table cell retyped → only that cell's run changes;
//! * a table row/column added or removed → `<a:tblGrid>` and the row list are
//!   rebuilt from cloned rows/cells, so every surviving cell keeps its XML;
//! * a shape added to an existing slide → a clone of its neighbour with the
//!   model's paragraphs and rectangle (a removed one drops its `p:sp` block);
//! * a slide added/deleted/reordered → part surgery: a fresh `slideN.xml` is
//!   wired in (or the part, its rels, its notes page and their content-type
//!   overrides are dropped) and every other part keeps its bytes;
//! * speaker notes edited on a slide with no notes page → the `notesSlideN.xml`
//!   part, its relationships and its content type are created (#3268).
//!
//! Everything else is refused with a typed [`PptxPatchWarning`]: a
//! picture/chart/smart-art added or removed that the model cannot express, a
//! grouped shape being moved or cloned next to, a table with merged cells, a
//! shape or cell with no XML to write into, speaker notes for a deck that ships
//! no notes master. A refused patch never writes a package — it reports the
//! warning and leaves the source untouched, so the caller can never claim a
//! lossy rebuild as a save.

use crate::ooxml::update_pptx_parts_and_structure;
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::alignment::{align_slides, SlideAlignment};
use super::fingerprint::ReferenceFingerprints;
use super::graph::{GraphFailure, GraphicGraphs};
use super::model::ModelSlide;
use super::notes_create::{apply_notes_creations, notes_master, NewNotes};
use super::planning::plan_slide;
use super::shape_plan::{align_shapes, model_rect};
use super::surgery::{
    apply_slide_changes_tracked, inherited_layout, NewSlide, SlideChanges,
};
use super::source::SourceTexts;

#[derive(Debug, PartialEq, Eq)]
pub enum PreservedPptx {
    /// Nothing changed: the original package is returned byte for byte.
    Unchanged(Vec<u8>, PptxPatchReport),
    /// Edits were written into the original package (slide parts, notes parts
    /// and/or the slide list).
    Patched(Vec<u8>, PptxPatchReport),
    /// The edits cannot be written safely. The original package is untouched
    /// and the report names every edit that was refused.
    Refused(PptxPatchReport),
}

/// Decides whether the model can be written back into the original package.
pub fn preserve_pptx(
    original: &[u8],
    source: &SourceTexts,
    model: &[ModelSlide],
) -> Result<PreservedPptx, String> {
    let mut report = PptxPatchReport::new();
    let alignment = align_slides(source, model);
    if alignment.is_ambiguous() {
        report.warn(PptxPatchWarning::SlideIdentityAmbiguous {
            slide: alignment.ambiguous_slides.first().copied().unwrap_or_default(),
        });
        return Ok(refused_from(report));
    }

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
            if baseline_slide.shapes.len() != source_slide.shapes.len() {
                continue;
            }
            let (mapping, _) = align_shapes(&source_slide.shapes, &model_slide.shapes);
            for (model_shape_index, source_shape_index) in mapping.iter().enumerate() {
                let Some(source_shape_index) = source_shape_index else {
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
                    return Ok(refused_from(report));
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
            }
        }
    }
    let model: &[ModelSlide] = &normalized;

    if model.is_empty() {
        // Deleting every slide leaves a presentation PowerPoint will not open.
        report.warn(PptxPatchWarning::EmptyPresentation);
        return Ok(refused_from(report));
    }

    // A new slide is written as a fresh part. Embedded media would need parts
    // this path does not copy, so they are refused instead of writing a slide
    // with a dangling relationship.
    for index in &alignment.added {
        if model[*index].needs_media {
            report.warn(PptxPatchWarning::SlideAddUnsupported { slide: *index });
            return Ok(refused_from(report));
        }
    }

    let mut patches = Vec::new();
    let mut structures = Vec::new();
    let mut notes: Vec<(usize, NewNotes)> = Vec::new();
    for (model_index, source_index) in &alignment.pairs {
        let source_slide = &source.slides[*source_index];
        let model_slide = &model[*model_index];
        if let Some(xml) = crate::ooxml::read_part_text(original, &source_slide.part)? {
            if crate::ooxml::scan::group_nesting_unresolved(&xml) {
                report.warn(PptxPatchWarning::GroupStructureUnresolved {
                    slide: *model_index,
                });
                return Ok(refused_from(report));
            }
        }
        let Some(edits) = plan_slide(*model_index, source_slide, model_slide, &mut report) else {
            return Ok(refused_from(report));
        };
        let touches_slide = edits.structure.is_some()
            || edits
                .patches
                .iter()
                .any(|patch| patch.part == source_slide.part);
        if touches_slide {
            if let Some(xml) =
                crate::ooxml::read_part_text(original, &source_slide.part)?
            {
                if let Some(id) = crate::ooxml::scan::duplicate_shape_id(&xml) {
                    report.warn(PptxPatchWarning::ShapeIdentityAmbiguous {
                        slide: *model_index,
                        shape: id as usize,
                    });
                    return Ok(refused_from(report));
                }
            }
        }
        patches.extend(edits.patches);
        if let Some(structure) = edits.structure {
            structures.push(structure);
        }
        if source_slide.notes.is_none() && !model_slide.notes.is_empty() {
            // The slide has no notes page: the page is created after the patch
            // pass, so the slide part is patched exactly once.
            notes.push((
                *model_index,
                NewNotes {
                    slide_part: source_slide.part.clone(),
                    lines: model_slide.notes.clone(),
                },
            ));
        }
    }

    // A new slide's notes page is addressed once the surgery names its part;
    // only whether it wants one is known here.
    let added_notes: Vec<usize> = alignment
        .added
        .iter()
        .copied()
        .filter(|index| !model[*index].notes.is_empty())
        .collect();
    if (!notes.is_empty() || !added_notes.is_empty()) && notes_master(original)?.is_none() {
        let slide = notes
            .first()
            .map(|(index, _)| *index)
            .or_else(|| added_notes.first().copied())
            .unwrap_or_default();
        report.warn(PptxPatchWarning::NotesMasterMissing { slide });
        return Ok(refused_from(report));
    }

    let chart_updates =
        super::chart_patch::plan_chart_updates(original, &alignment.pairs, source, model);
    let changes = build_changes(original, source, model, &alignment);
    if patches.is_empty()
        && structures.is_empty()
        && changes.is_none()
        && notes.is_empty()
        && chart_updates.is_empty()
    {
        return Ok(PreservedPptx::Unchanged(original.to_vec(), report));
    }

    // #4261 — a text patch must never replace or detach a native chart,
    // embedded workbook or SmartArt graph. Snapshot every surviving slide's
    // graphic-frame graph first: an incomplete graph refuses the save, and the
    // same snapshot verifies the patched package kept every graph part and
    // frame XML byte-identical.
    let protected_parts: Vec<String> = source
        .slides
        .iter()
        .enumerate()
        .filter(|(index, _)| !alignment.removed.contains(index))
        .map(|(_, slide)| slide.part.clone())
        .collect();
    let graphs = match GraphicGraphs::capture(original, &protected_parts) {
        Ok(graphs) => graphs,
        Err(failure) => {
            return Ok(refuse_graph(source, failure, false, report));
        }
    };
    // #4697 — independent reference fingerprints over layout ancestry, theme,
    // timing targets, transitions, chart links and media. Captured before the
    // patch and verified against the written package below.
    let references = match ReferenceFingerprints::capture(original, &protected_parts) {
        Ok(references) => references,
        Err(failure) => {
            log::warn!(
                "slides export: reference fingerprint on {} refused: {}",
                failure.slide_part,
                failure.detail
            );
            let slide = source
                .slides
                .iter()
                .position(|slide| slide.part == failure.slide_part)
                .unwrap_or_default();
            report.warn(PptxPatchWarning::ReferenceFingerprintChanged {
                slide,
                kind: failure.kind.to_string(),
            });
            return Ok(refused_from(report));
        }
    };

    let mut parts_written = 0usize;
    let mut bytes = original.to_vec();
    if !patches.is_empty() || !structures.is_empty() {
        // Text and structure are written in one pass over each part, so a shape
        // index never shifts between the two plans.
        let patched = update_pptx_parts_and_structure(original, &patches, &structures)?;
        parts_written = patched.slides_patched;
        bytes = patched.bytes;
    }
    if let Some(changes) = &changes {
        let order_only = changes.new_slides.is_empty() && changes.removed.is_empty();
        parts_written += changes.new_slides.len() + changes.removed.len();
        if order_only {
            // The deck-level rewrite itself is the change.
            parts_written += 1;
        }
        let applied = match apply_slide_changes_tracked(&bytes, changes) {
            Ok(applied) => applied,
            Err(error) => {
                let slide = alignment.removed.first().copied().unwrap_or_default();
                log::warn!("slides export: slide surgery refused: {error}");
                if order_only {
                    report.warn(PptxPatchWarning::SlideOrderBlocked { slide });
                } else {
                    report.warn(PptxPatchWarning::SlideDeleteBlocked { slide });
                }
                return Ok(refused_from(report));
            }
        };
        for (model_index, part) in applied.created {
            if let Some(slide) = model.get(model_index) {
                if !slide.notes.is_empty() {
                    notes.push((
                        model_index,
                        NewNotes {
                            slide_part: part,
                            lines: slide.notes.clone(),
                        },
                    ));
                }
            }
        }
        bytes = applied.bytes;
    }
    if !notes.is_empty() {
        let written: usize = notes
            .iter()
            .map(|(_, creation)| creation.lines.len())
            .sum();
        report.re_emitted = report.re_emitted.saturating_add(written);
        let creations: Vec<NewNotes> = notes.into_iter().map(|(_, notes)| notes).collect();
        parts_written += creations.len();
        bytes = apply_notes_creations(&bytes, &creations)?;
    }
    if !chart_updates.is_empty() {
        let targets: Vec<String> = chart_updates.keys().cloned().collect();
        let mut chart_parts_written = 0usize;
        bytes = crate::ooxml::rewrite_package(&bytes, &targets, |name, content| {
            let Some(updated) = chart_updates.get(name) else {
                return Ok(None);
            };
            if updated.as_slice() == content {
                return Ok(None);
            }
            chart_parts_written = chart_parts_written.saturating_add(1);
            Ok(Some(updated.clone()))
        })?;
        parts_written = parts_written.saturating_add(chart_parts_written);
    }
    if parts_written == 0 {
        // The plan addressed nothing the scanner could find again: never
        // report a patch that did not happen.
        return Err("the patch plan wrote nothing into the source package".to_string());
    }
    if let Err(failure) = graphs.verify_with_chart_updates(&bytes, &chart_updates) {
        return Ok(refuse_graph(source, failure, true, report));
    }
    if let Err(failure) = references.verify(&bytes) {
        log::warn!(
            "slides export: reference fingerprint changed on {}: {}",
            failure.slide_part,
            failure.detail
        );
        let slide = source
            .slides
            .iter()
            .position(|slide| slide.part == failure.slide_part)
            .unwrap_or_default();
        report.warn(PptxPatchWarning::ReferenceFingerprintChanged {
            slide,
            kind: failure.kind.to_string(),
        });
        return Ok(refused_from(report));
    }
    report.slides_patched = parts_written;
    Ok(PreservedPptx::Patched(bytes, report))
}

/// Names the native graph that refused the save and writes nothing.
fn refuse_graph(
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
fn refused_from(report: PptxPatchReport) -> PreservedPptx {
    PreservedPptx::Refused(PptxPatchReport {
        slides_patched: 0,
        preserved: 0,
        re_emitted: 0,
        warnings: report.warnings,
    })
}

/// The structural change, or `None` when the slide list and its order are the
/// ones the package already has.
fn build_changes<'a>(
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
