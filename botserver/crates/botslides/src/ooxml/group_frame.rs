//! Per-slide `p:grpSp` transform index for whole-group translation (#4847).

use std::collections::BTreeMap;

use super::timing_index::first_cnvpr_id;
use super::timing_model::GroupFrame;
use super::xml::{attr_any_local, attr_unprefixed, Document, Element};

pub(crate) fn build_group_frames(document: &Document) -> BTreeMap<u32, GroupFrame> {
    let mut frames = BTreeMap::new();
    for (index, element) in document.elements.iter().enumerate() {
        if element.local != "grpSp" {
            continue;
        }
        let Some(id) = first_cnvpr_id(document, index) else {
            continue;
        };
        let mut parent_groups = Vec::new();
        let mut cursor = element.parent;
        while let Some(parent_index) = cursor {
            let Some(parent) = document.elements.get(parent_index) else {
                break;
            };
            if parent.local == "grpSp" {
                if let Some(group_id) = first_cnvpr_id(document, parent_index) {
                    parent_groups.push(group_id);
                }
            }
            cursor = parent.parent;
        }
        parent_groups.reverse();
        frames.insert(id, group_frame(document, index, id, parent_groups));
    }
    frames
}

fn group_frame(
    document: &Document,
    group_index: usize,
    id: u32,
    parent_groups: Vec<u32>,
) -> GroupFrame {
    let mut frame = GroupFrame {
        id,
        parent_groups,
        off_emu: (0, 0),
        ext_emu: (0, 0),
        ch_off_emu: (0, 0),
        ch_ext_emu: (0, 0),
        rotation_raw: 0,
        flip_h: false,
        flip_v: false,
        transform_valid: false,
        off_ranges: None,
    };
    let Some(props_index) = document
        .children(group_index)
        .find(|(_, child)| child.local == "grpSpPr")
        .map(|(index, _)| index)
    else {
        return frame;
    };
    let Some(xfrm_index) = document
        .children(props_index)
        .find(|(_, child)| child.local == "xfrm")
        .map(|(index, _)| index)
    else {
        return frame;
    };
    let Some(xfrm) = document.element(xfrm_index) else {
        return frame;
    };
    frame.rotation_raw = attr_i64(xfrm, "rot").unwrap_or(0);
    frame.flip_h = attr_flag(xfrm, "flipH");
    frame.flip_v = attr_flag(xfrm, "flipV");
    let child = |local: &str| -> Option<&Element> {
        let index = document
            .children(xfrm_index)
            .find(|(_, element)| element.local == local)
            .map(|(index, _)| index)?;
        document.element(index)
    };
    let (Some(off), Some(ext), Some(ch_off), Some(ch_ext)) = (
        child("off"),
        child("ext"),
        child("chOff"),
        child("chExt"),
    ) else {
        return frame;
    };
    let parsed = (
        attr_i64(off, "x"),
        attr_i64(off, "y"),
        attr_i64(ext, "cx"),
        attr_i64(ext, "cy"),
        attr_i64(ch_off, "x"),
        attr_i64(ch_off, "y"),
        attr_i64(ch_ext, "cx"),
        attr_i64(ch_ext, "cy"),
    );
    let (
        Some(off_x),
        Some(off_y),
        Some(ext_cx),
        Some(ext_cy),
        Some(ch_off_x),
        Some(ch_off_y),
        Some(ch_ext_cx),
        Some(ch_ext_cy),
    ) = parsed
    else {
        return frame;
    };
    frame.off_emu = (off_x, off_y);
    frame.ext_emu = (ext_cx, ext_cy);
    frame.ch_off_emu = (ch_off_x, ch_off_y);
    frame.ch_ext_emu = (ch_ext_cx, ch_ext_cy);
    frame.transform_valid = true;
    frame.off_ranges = match (attr_range(off, "x"), attr_range(off, "y")) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    };
    frame
}

fn attr_i64(element: &Element, name: &str) -> Option<i64> {
    attr_unprefixed(element, name)
        .or_else(|| attr_any_local(element, name))?
        .trim()
        .parse::<i64>()
        .ok()
}

fn attr_range(element: &Element, name: &str) -> Option<(usize, usize)> {
    element
        .attrs
        .iter()
        .find(|attr| attr.prefix.is_empty() && attr.local == name)
        .map(|attr| (attr.value_start, attr.value_end))
}

fn attr_flag(element: &Element, name: &str) -> bool {
    attr_unprefixed(element, name)
        .or_else(|| attr_any_local(element, name))
        .is_some_and(|value| value.trim() == "1" || value.trim().eq_ignore_ascii_case("true"))
}
