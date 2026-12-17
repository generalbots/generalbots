//! Per-slide nonvisual shape index for timing/dependency resolution (#4260).
//!
//! The index is keyed by every `p:cNvPr/@id` of the slide (shapes, groups,
//! pictures, connectors and graphic frames) and records the object kind, the
//! parent group id path, a content signature and stacking order. A shape's
//! position among its siblings is never used as its identity.

use std::collections::BTreeMap;

use super::timing_model::ShapeIndexEntry;
use super::xml::{attr_any_local, attr_unprefixed, element_matches, Document, Element};
use super::xml::{DRAWING_NS, PRESENTATION_NS};

pub(crate) fn build_shape_index(
    document: &Document,
    xml: &str,
) -> BTreeMap<u32, ShapeIndexEntry> {
    let mut entries = BTreeMap::new();
    let mut order = 0usize;
    for (index, element) in document.elements.iter().enumerate() {
        if element.local != "cNvPr" {
            continue;
        }
        let Some(id) = parse_u32_attr(element, "id") else {
            continue;
        };
        let Some((_, owner)) = owning_shape(document, index) else {
            continue;
        };
        let mut parent_groups = Vec::new();
        let mut cursor = owner.parent;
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
        let name = attr_unprefixed(element, "name")
            .or_else(|| attr_any_local(element, "name"))
            .unwrap_or("")
            .trim();
        let raw = xml.get(owner.start..owner.end).unwrap_or_default();
        let text = super::scan::paragraphs(raw)
            .into_iter()
            .map(|paragraph| paragraph.text.trim().to_string())
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let content_signature = format!("{}|{}|{}", owner.local, name, text);
        entries.entry(id).or_insert_with(|| ShapeIndexEntry {
            object_type: owner.local.clone(),
            parent_groups,
            content_signature,
            stacking_order: order,
        });
        order = order.saturating_add(1);
    }
    entries
}

pub(crate) fn owning_shape(document: &Document, from: usize) -> Option<(usize, &Element)> {
    let mut cursor = document.elements.get(from)?.parent;
    while let Some(index) = cursor {
        let element = document.elements.get(index)?;
        if is_shape_owner(element) {
            return Some((index, element));
        }
        cursor = element.parent;
    }
    None
}

fn is_shape_owner(element: &Element) -> bool {
    if !matches!(
        element.local.as_str(),
        "sp" | "grpSp" | "pic" | "cxnSp" | "graphicFrame" | "contentPart" | "oleObj" | "spTree"
    ) {
        return false;
    }
    element_matches(element, element.local.as_str(), PRESENTATION_NS)
        || element_matches(element, element.local.as_str(), DRAWING_NS)
}

pub(crate) fn first_cnvpr_id(document: &Document, root: usize) -> Option<u32> {
    document
        .descendants(root)
        .into_iter()
        .find(|(_, child)| child.local == "cNvPr")
        .and_then(|(_, child)| parse_u32_attr(child, "id"))
}

pub(crate) fn parse_u32_attr(element: &Element, name: &str) -> Option<u32> {
    attr_unprefixed(element, name)
        .or_else(|| attr_any_local(element, name))?
        .trim()
        .parse::<u32>()
        .ok()
}

/// Shape ids in document order (`p:sp` only, matching `scan_shapes`).
pub(crate) fn scan_shape_ids(xml: &str) -> Vec<Option<u32>> {
    let Ok(document) = Document::parse(xml) else {
        return Vec::new();
    };
    let mut ids = Vec::new();
    for element in &document.elements {
        if !element_matches(element, "sp", PRESENTATION_NS) {
            continue;
        }
        let index = document
            .elements
            .iter()
            .position(|candidate| std::ptr::eq(candidate, element));
        let Some(index) = index else {
            ids.push(None);
            continue;
        };
        let id = document
            .descendants(index)
            .into_iter()
            .find(|(_, child)| child.local == "cNvPr")
            .and_then(|(_, child)| parse_u32_attr(child, "id"));
        ids.push(id);
    }
    ids
}

/// Counts `p:graphicFrame` elements that are not native tables. Charts,
/// diagrams and embedded objects are preserved as package content; the model
/// may represent some of them as read-only placeholders.
pub(crate) fn count_non_table_graphic_frames(xml: &str) -> usize {
    let Ok(document) = Document::parse(xml) else {
        return 0;
    };
    let mut count = 0usize;
    for (index, element) in document.elements.iter().enumerate() {
        if !element_matches(element, "graphicFrame", PRESENTATION_NS) {
            continue;
        }
        let is_table = document
            .descendants(index)
            .into_iter()
            .any(|(_, child)| element_matches(child, "tbl", DRAWING_NS));
        if !is_table {
            count += 1;
        }
    }
    count
}
