//! #4847 — structural splice and reopen verification for slide group moves.
//!
//! Only the parent `p:grpSpPr/a:xfrm/a:off` attribute values are rewritten.
//! Child geometry, `a:chOff`/`a:chExt`, connector ids, timing blocks and
//! z-order stay byte-identical, and verification reparses the result before a
//! save is reported.

use super::edits::Edit;
use super::plan::GroupOffsetPatch;
use super::scan::{scan_shapes, shape_identity_issue};
use super::timing_model::TimingInfo;

pub(crate) fn push_group_offset_edits(
    part: &str,
    timing: &TimingInfo,
    patch: &GroupOffsetPatch,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    let frame = timing.groups.get(&patch.group_id).ok_or_else(|| {
        format!("{part}: group id {} is not in the source package", patch.group_id)
    })?;
    if !frame.transform_valid {
        return Err(format!(
            "{part}: group id {} has no readable a:xfrm transform",
            patch.group_id
        ));
    }
    if frame.rotation_raw != 0 || frame.flip_h || frame.flip_v {
        return Err(format!(
            "{part}: group id {} has a rotated or flipped transform that cannot be translated by a:off alone",
            patch.group_id
        ));
    }
    let Some((x_range, y_range)) = frame.off_ranges else {
        return Err(format!(
            "{part}: group id {} has no writable a:off attributes",
            patch.group_id
        ));
    };
    if frame.off_emu.0 != patch.new_off_emu.0 {
        edits.push(Edit::new(
            x_range.0,
            x_range.1,
            patch.new_off_emu.0.to_string(),
            *seq,
        ));
        *seq = seq.saturating_add(1);
    }
    if frame.off_emu.1 != patch.new_off_emu.1 {
        edits.push(Edit::new(
            y_range.0,
            y_range.1,
            patch.new_off_emu.1.to_string(),
            *seq,
        ));
        *seq = seq.saturating_add(1);
    }
    Ok(())
}

pub(crate) fn verify_group_translation(
    before_xml: &str,
    after_xml: &str,
    before_timing: &TimingInfo,
    part: &str,
    groups: &[GroupOffsetPatch],
) -> Result<(), String> {
    if let Some(issue) = shape_identity_issue(after_xml) {
        return Err(format!("{part}: {}", issue.describe()));
    }
    let after_timing = super::timing::scan_timing(after_xml);
    if after_timing.shape_index != before_timing.shape_index {
        return Err(format!(
            "{part}: translating a group changed the drawing-index identities or z-order"
        ));
    }
    if after_timing.referenced_shape_ids() != before_timing.referenced_shape_ids()
        || after_timing.connectors != before_timing.connectors
        || after_timing.build_order != before_timing.build_order
    {
        return Err(format!(
            "{part}: translating a group changed timing or connector references"
        ));
    }
    for patch in groups {
        let before = before_timing.groups.get(&patch.group_id).ok_or_else(|| {
            format!("{part}: group id {} missing before patch", patch.group_id)
        })?;
        let after = after_timing.groups.get(&patch.group_id).ok_or_else(|| {
            format!("{part}: group id {} missing after patch", patch.group_id)
        })?;
        if !after.transform_valid
            || after.off_emu != patch.new_off_emu
            || after.ext_emu != before.ext_emu
            || after.ch_off_emu != before.ch_off_emu
            || after.ch_ext_emu != before.ch_ext_emu
            || after.rotation_raw != before.rotation_raw
            || after.flip_h != before.flip_h
            || after.flip_v != before.flip_v
        {
            return Err(format!(
                "{part}: group id {} transform did not keep its child coordinate space or offset",
                patch.group_id
            ));
        }
    }
    let before_shapes = scan_shapes(before_xml);
    let after_shapes = scan_shapes(after_xml);
    if before_shapes.len() != after_shapes.len() {
        return Err(format!(
            "{part}: translating a group changed the slide's shape count"
        ));
    }
    for (before, after) in before_shapes.iter().zip(after_shapes.iter()) {
        if before.id != after.id
            || before.grouped != after.grouped
            || before.geometry.as_ref().map(|geometry| geometry.emu)
                != after.geometry.as_ref().map(|geometry| geometry.emu)
        {
            return Err(format!(
                "{part}: translating a group moved or resized a child shape's authored geometry"
            ));
        }
    }
    Ok(())
}
