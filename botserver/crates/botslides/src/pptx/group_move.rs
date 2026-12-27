//! #4847 — plan whole top-level slide-group translations.
//!
//! The import model flattens a `p:grpSp`'s children into slide coordinates. A
//! user dragging the group in the editor moves every child by one identical
//! delta. This planner resolves the enclosing top-level group through the
//! drawing index, calls the shared checked transform once, and emits only a
//! parent `a:off` patch. Arbitrary child moves, nested/rotated transforms and
//! connectors crossing the group boundary stay refused.

use std::collections::BTreeSet;

use botooxml::slide_group::{
    project_group_child_bounds, translate_slide_group, GroupBoxEmu, ProjectedGroupChild,
    SlideEndpoint, SlideGroupChild, SlideGroupConnectorLink, SlideGroupMoveInput,
    SlideGroupRefusal,
};
use botooxml::units::Unit;

use crate::ooxml::plan::{GeometryPx, GroupOffsetPatch};
use crate::ooxml::scan::Shape;
use crate::ooxml::timing_model::TimingInfo;
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::model::ModelSlide;
use super::shape_plan::model_rect;
use super::source::SourceSlide;

const RECT_TOLERANCE: f64 = 1e-4;
const PROJECTION_TOLERANCE: f64 = 0.01;

pub(super) struct PlannedGroupMoves {
    /// Source shape indices translated by a group parent offset.
    pub covered: BTreeSet<usize>,
    pub patches: Vec<GroupOffsetPatch>,
}

fn close(left: f64, right: f64, tolerance: f64) -> bool {
    left.is_finite() && right.is_finite() && (left - right).abs() <= tolerance
}

fn rect_close(left: &GeometryPx, right: &GeometryPx) -> bool {
    close(left.x, right.x, RECT_TOLERANCE)
        && close(left.y, right.y, RECT_TOLERANCE)
        && close(left.width, right.width, RECT_TOLERANCE)
        && close(left.height, right.height, RECT_TOLERANCE)
}

fn shape_bounds_emu(shape: &Shape) -> Option<GroupBoxEmu> {
    let geometry = shape.geometry.as_ref()?;
    let (x, y, width, height) = geometry.emu;
    Some(GroupBoxEmu {
        x,
        y,
        width,
        height,
    })
}

fn refusal_warning(
    slide: usize,
    part: &str,
    refusal: SlideGroupRefusal,
    shape: usize,
) -> PptxPatchWarning {
    match refusal {
        SlideGroupRefusal::DuplicateId(id) => PptxPatchWarning::ShapeIdentityAmbiguous {
            slide,
            shape: id as usize,
        },
        SlideGroupRefusal::Overflow
        | SlideGroupRefusal::NonFiniteDelta
        | SlideGroupRefusal::InvalidChildBounds(_) => PptxPatchWarning::GeometryOutOfRange {
            part: part.to_string(),
            shape,
        },
        _ => PptxPatchWarning::GroupedShapeGeometry { slide, shape },
    }
}

/// Plans translations for every top-level group whose model children moved by
/// one identical delta. Returns `None` after recording a typed refusal.
pub(super) fn plan_group_moves(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    mapping: &[Option<usize>],
    report: &mut PptxPatchReport,
) -> Option<PlannedGroupMoves> {
    let mut source_to_model: Vec<Option<usize>> = vec![None; source.shapes.len()];
    for (model_index, source_index) in mapping.iter().enumerate() {
        if let Some(source_index) = *source_index {
            if let Some(slot) = source_to_model.get_mut(source_index) {
                *slot = Some(model_index);
            }
        }
    }

    let mut candidate_groups: BTreeSet<u32> = BTreeSet::new();
    for (source_index, shape) in source.shapes.iter().enumerate() {
        if !shape.grouped {
            continue;
        }
        let Some(model_index) = source_to_model.get(source_index).copied().flatten() else {
            continue;
        };
        let Some(model_shape) = model.shapes.get(model_index) else {
            continue;
        };
        let Some(local_rect) = model_rect(shape) else {
            continue;
        };
        if rect_close(&model_shape.rect, &local_rect) {
            continue;
        }
        if let Some(issue) = &source.timing.shape_identity_issue {
            report.warn(PptxPatchWarning::ShapeIdentityAmbiguous {
                slide: index,
                shape: issue.warning_shape(),
            });
            return None;
        }
        let Some(shape_id) = shape.id else {
            continue;
        };
        let Some(entry) = source.timing.shape_index.get(&shape_id) else {
            continue;
        };
        if entry.parent_groups.len() == 1 {
            candidate_groups.insert(entry.parent_groups[0]);
        }
    }

    let mut planned = PlannedGroupMoves {
        covered: BTreeSet::new(),
        patches: Vec::new(),
    };
    for group_id in candidate_groups {
        match plan_one_group(index, source, model, &source_to_model, group_id) {
            Ok(Some((patch, covered))) => {
                planned.patches.push(patch);
                planned.covered.extend(covered);
            }
            Ok(None) => {}
            Err(warning) => {
                report.warn(warning);
                return None;
            }
        }
    }
    Some(planned)
}

fn plan_one_group(
    slide: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    source_to_model: &[Option<usize>],
    group_id: u32,
) -> Result<Option<(GroupOffsetPatch, Vec<usize>)>, PptxPatchWarning> {
    let timing = &source.timing;
    let first_shape = first_group_shape_index(source, timing, group_id).unwrap_or(0);
    let Some(frame) = timing.groups.get(&group_id) else {
        return Err(PptxPatchWarning::GroupedShapeGeometry {
            slide,
            shape: first_shape,
        });
    };
    let nested_group = timing
        .groups
        .values()
        .any(|candidate| candidate.parent_groups.contains(&group_id));
    if !frame.parent_groups.is_empty() || nested_group {
        return Err(PptxPatchWarning::GroupedShapeGeometry {
            slide,
            shape: first_shape,
        });
    }
    let unsupported_child = timing.shape_index.values().any(|entry| {
        entry.parent_groups.contains(&group_id)
            && entry.object_type != "sp"
            && entry.object_type != "cxnSp"
    });
    if unsupported_child {
        return Err(PptxPatchWarning::GroupedShapeGeometry {
            slide,
            shape: first_shape,
        });
    }

    let mut source_children: Vec<(usize, usize, &Shape, u32)> = Vec::new();
    for (source_index, shape) in source.shapes.iter().enumerate() {
        let Some(shape_id) = shape.id else {
            continue;
        };
        let Some(entry) = timing.shape_index.get(&shape_id) else {
            continue;
        };
        if entry.object_type != "sp" || !entry.parent_groups.contains(&group_id) {
            continue;
        }
        let Some(model_index) = source_to_model.get(source_index).copied().flatten() else {
            return Err(PptxPatchWarning::GroupedShapeGeometry {
                slide,
                shape: source_index,
            });
        };
        source_children.push((source_index, model_index, shape, shape_id));
    }
    if source_children.is_empty() {
        return Err(PptxPatchWarning::GroupedShapeGeometry {
            slide,
            shape: first_shape,
        });
    }

    let mut shared_children = Vec::with_capacity(source_children.len());
    let mut expected_delta: Option<(f64, f64)> = None;
    let mut any_moved = false;
    for (source_index, model_index, shape, shape_id) in &source_children {
        let Some(local_bounds) = shape_bounds_emu(shape) else {
            return Err(PptxPatchWarning::GroupedShapeGeometry {
                slide,
                shape: *source_index,
            });
        };
        let local_rect = model_rect(shape).ok_or(PptxPatchWarning::GroupedShapeGeometry {
            slide,
            shape: *source_index,
        })?;
        let Some(model_shape) = model.shapes.get(*model_index) else {
            return Err(PptxPatchWarning::GroupedShapeGeometry {
                slide,
                shape: *source_index,
            });
        };
        let (delta, moved) = if rect_close(&model_shape.rect, &local_rect) {
            ((0.0, 0.0), false)
        } else {
            let (_, world_bounds) = project_group_child_bounds(
                frame.off_emu,
                frame.ext_emu,
                frame.ch_off_emu,
                frame.ch_ext_emu,
                local_bounds,
            )
            .map_err(|refusal| refusal_warning(slide, &source.part, refusal, *source_index))?;
            if !close(model_shape.rect.width, world_bounds.width_css_px, RECT_TOLERANCE)
                || !close(model_shape.rect.height, world_bounds.height_css_px, RECT_TOLERANCE)
            {
                return Err(PptxPatchWarning::GroupedShapeGeometry {
                    slide,
                    shape: *source_index,
                });
            }
            (
                (
                    model_shape.rect.x - world_bounds.x_css_px,
                    model_shape.rect.y - world_bounds.y_css_px,
                ),
                true,
            )
        };
        if !delta.0.is_finite() || !delta.1.is_finite() {
            return Err(PptxPatchWarning::GeometryOutOfRange {
                part: source.part.clone(),
                shape: *source_index,
            });
        }
        match expected_delta {
            None => expected_delta = Some(delta),
            Some(expected) => {
                if !close(delta.0, expected.0, RECT_TOLERANCE)
                    || !close(delta.1, expected.1, RECT_TOLERANCE)
                {
                    return Err(PptxPatchWarning::GroupedShapeGeometry {
                        slide,
                        shape: *source_index,
                    });
                }
            }
        }
        any_moved = any_moved || moved;
        shared_children.push(SlideGroupChild {
            id: *shape_id,
            local_bounds_emu: local_bounds,
        });
    }
    let Some(delta) = expected_delta else {
        return Ok(None);
    };
    if !any_moved || (close(delta.0, 0.0, RECT_TOLERANCE) && close(delta.1, 0.0, RECT_TOLERANCE)) {
        return Ok(None);
    }

    let connectors = group_connectors(timing, group_id, slide, first_shape)?;
    let input = SlideGroupMoveInput {
        group_id,
        source_revision: 0,
        group_present: true,
        group_duplicate: false,
        group_top_level: frame.parent_groups.is_empty(),
        group_nested: nested_group,
        group_rotated: frame.rotation_raw != 0,
        group_flipped: frame.flip_h || frame.flip_v,
        parent_origin_emu: frame.off_emu,
        parent_extent_emu: frame.ext_emu,
        child_origin_emu: frame.ch_off_emu,
        child_extent_emu: frame.ch_ext_emu,
        delta,
        delta_unit: Unit::Point,
        children: shared_children,
        connectors,
    };
    let output = translate_slide_group(&input)
        .map_err(|refusal| refusal_warning(slide, &source.part, refusal, first_shape))?;
    verify_projection(&source_children, model, &output.projected_children)
        .map_err(|shape| PptxPatchWarning::GroupedShapeGeometry { slide, shape })?;
    let covered = source_children
        .iter()
        .map(|(source_index, _, _, _)| *source_index)
        .collect();
    Ok(Some((
        GroupOffsetPatch {
            group_id,
            new_off_emu: output.new_parent_off_emu,
        },
        covered,
    )))
}

fn first_group_shape_index(source: &SourceSlide, timing: &TimingInfo, group_id: u32) -> Option<usize> {
    source.shapes.iter().position(|shape| {
        shape.id.is_some_and(|id| {
            timing
                .shape_index
                .get(&id)
                .is_some_and(|entry| entry.parent_groups.contains(&group_id))
        })
    })
}

fn group_connectors(
    timing: &TimingInfo,
    group_id: u32,
    slide: usize,
    first_shape: usize,
) -> Result<Vec<SlideGroupConnectorLink>, PptxPatchWarning> {
    let mut connectors = Vec::new();
    for link in &timing.connectors {
        let connector_in_group = link
            .connector_id
            .and_then(|id| timing.shape_index.get(&id))
            .is_some_and(|entry| entry.parent_groups.contains(&group_id));
        let target_in_group = link.target_id == group_id
            || timing
                .shape_index
                .get(&link.target_id)
                .is_some_and(|entry| entry.parent_groups.contains(&group_id));
        if !connector_in_group && !target_in_group {
            continue;
        }
        let Some(connector_id) = link.connector_id else {
            return Err(PptxPatchWarning::GroupedShapeGeometry {
                slide,
                shape: first_shape,
            });
        };
        let endpoint = match link.endpoint.as_str() {
            "stCxn" => SlideEndpoint::Start,
            "endCxn" => SlideEndpoint::End,
            _ => continue,
        };
        connectors.push(SlideGroupConnectorLink {
            connector_id,
            endpoint,
            target_id: link.target_id,
            connector_in_group,
            target_in_group,
        });
    }
    Ok(connectors)
}

fn verify_projection(
    source_children: &[(usize, usize, &Shape, u32)],
    model: &ModelSlide,
    projected: &[ProjectedGroupChild],
) -> Result<(), usize> {
    if source_children.len() != projected.len() {
        return Err(source_children.first().map(|item| item.0).unwrap_or(0));
    }
    for ((source_index, model_index, _, _), child) in source_children.iter().zip(projected.iter()) {
        let Some(model_shape) = model.shapes.get(*model_index) else {
            return Err(*source_index);
        };
        let rect = model_shape.rect;
        if !close(rect.x, child.bounds.x_css_px, PROJECTION_TOLERANCE)
            || !close(rect.y, child.bounds.y_css_px, PROJECTION_TOLERANCE)
            || !close(rect.width, child.bounds.width_css_px, PROJECTION_TOLERANCE)
            || !close(rect.height, child.bounds.height_css_px, PROJECTION_TOLERANCE)
        {
            return Err(*source_index);
        }
    }
    Ok(())
}
