//! Verifiable reorder semantics for sections, custom shows and internal links
//! (#4699). Anything whose meaning cannot be proved blocks the reorder.

use std::collections::{HashMap, HashSet};

use crate::ooxml::package::read_part_text;
use crate::ooxml::xml::{
    attr_any_local, attr_in_ns, attr_unprefixed, resolve_part_target, Document, OFFICE_REL_NS,
};

use super::surgery::{rels_part_name, target_part};
use super::surgery_parts::{relationships, slide_id_entries, Relationship};

/// Validates a pure existing-slide reorder and rewrites section slide lists to
/// the new global order. Custom-show order is intentionally independent and is
/// kept byte-identical; internal slide links must keep pointing at kept slides.
pub(super) fn validate_reorder_semantics(
    original: &[u8],
    presentation: &str,
    entries: &[Relationship],
    kept_parts: &HashSet<&str>,
    requested_parts: &[&str],
) -> Result<String, String> {
    let document = Document::parse(presentation)
        .map_err(|error| format!("presentation.xml is unreadable: {error}"))?;
    let slide_entries = slide_id_entries(presentation);
    let mut current_parts = HashSet::new();
    for slide in &slide_entries {
        let Some(entry) = entries
            .iter()
            .find(|entry| entry.is_slide && entry.id == slide.rid)
        else {
            return Err(format!(
                "slide list references missing presentation relationship {}",
                slide.rid
            ));
        };
        current_parts.insert(target_part(&entry.target));
    }
    for part in requested_parts {
        if !current_parts.contains(*part) {
            return Err(format!("slide order names unknown slide part {part}"));
        }
    }
    for part in &current_parts {
        if !requested_parts.contains(&part.as_str()) {
            return Err(format!("slide order omits slide part {part}"));
        }
    }

    let mut positions: HashMap<u32, usize> = HashMap::new();
    for (position, part) in requested_parts.iter().enumerate() {
        let entry = entries
            .iter()
            .find(|entry| entry.is_slide && target_part(&entry.target) == *part)
            .ok_or_else(|| format!("{part} has no presentation relationship"))?;
        let slide = slide_entries
            .iter()
            .find(|slide| slide.rid == entry.id)
            .ok_or_else(|| format!("{part} has no p:sldId entry"))?;
        if positions.insert(slide.id, position).is_some() {
            return Err(format!(
                "slide order repeats persistent slide id {}",
                slide.id
            ));
        }
    }

    for (index, element) in document.elements.iter().enumerate() {
        if element.local != "custShow" {
            continue;
        }
        for (_, child) in document.descendants(index) {
            if child.local != "sld" {
                continue;
            }
            let Some(relationship_id) = attr_in_ns(child, "id", OFFICE_REL_NS)
                .or_else(|| attr_any_local(child, "id"))
            else {
                return Err("custom show slide reference has no relationship id".to_string());
            };
            let Some(entry) = entries
                .iter()
                .find(|entry| entry.is_slide && entry.id == relationship_id.trim())
            else {
                return Err(format!(
                    "custom show references unknown slide relationship {relationship_id}"
                ));
            };
            let part = target_part(&entry.target);
            if !kept_parts.contains(part.as_str()) {
                return Err(format!(
                    "custom show references slide {part} that is not kept by the reorder"
                ));
            }
        }
    }

    let mut section_replacements: Vec<(usize, usize, String)> = Vec::new();
    let mut seen_section_slides: HashSet<u32> = HashSet::new();
    let mut previous_section_end: Option<usize> = None;
    for (index, element) in document.elements.iter().enumerate() {
        if element.local != "section" {
            continue;
        }
        let Some((list_index, list)) = document
            .children(index)
            .find(|(_, child)| child.local == "sldIdLst")
        else {
            if document
                .descendants(index)
                .into_iter()
                .any(|(_, child)| child.local == "sldId")
            {
                return Err("section slide references have no sldIdLst".to_string());
            }
            continue;
        };
        let mut slides: Vec<(usize, String)> = Vec::new();
        for (_, child) in document.children(list_index) {
            if child.local != "sldId" {
                continue;
            }
            let Some(raw_id) = attr_unprefixed(child, "id")
                .or_else(|| attr_any_local(child, "id"))
            else {
                return Err("section slide reference has no persistent id".to_string());
            };
            let Ok(id) = raw_id.trim().parse::<u32>() else {
                return Err(format!("section slide id {raw_id} is not numeric"));
            };
            let Some(&position) = positions.get(&id) else {
                return Err(format!(
                    "section references slide id {id} that is not kept by the reorder"
                ));
            };
            if !seen_section_slides.insert(id) {
                return Err(format!("section repeats slide id {id}"));
            }
            slides.push((
                position,
                presentation
                    .get(child.start..child.end)
                    .unwrap_or_default()
                    .to_string(),
            ));
        }
        if slides.is_empty() {
            continue;
        }
        slides.sort_by_key(|(position, _)| *position);
        let first = slides[0].0;
        let last = slides[slides.len() - 1].0;
        if last.saturating_sub(first).saturating_add(1) != slides.len() {
            return Err(
                "section slides are not contiguous after the reorder; section membership cannot be preserved"
                    .to_string(),
            );
        }
        if previous_section_end.is_some_and(|previous| first <= previous) {
            return Err("section order would change after the reorder".to_string());
        }
        previous_section_end = Some(last);
        let new_inner: String = slides.into_iter().map(|(_, tag)| tag).collect();
        let inner_start = list.open_end;
        let inner_end = list.close_start.unwrap_or(list.end);
        if presentation.get(inner_start..inner_end) != Some(new_inner.as_str()) {
            section_replacements.push((inner_start, inner_end, new_inner));
        }
    }
    section_replacements.sort_by(|left, right| right.0.cmp(&left.0));
    let mut rewritten = presentation.to_string();
    for (start, end, replacement) in section_replacements {
        if start <= end && end <= rewritten.len() {
            rewritten.replace_range(start..end, &replacement);
        }
    }

    let mut kept: Vec<&str> = kept_parts.iter().copied().collect();
    kept.sort_unstable();
    for part in kept {
        let Some(xml) = read_part_text(original, part)? else {
            continue;
        };
        let rels = read_part_text(original, &rels_part_name(part))?;
        let slide_relationships = rels
            .as_deref()
            .map(relationships)
            .unwrap_or_default();
        for rel in &slide_relationships {
            if !rel.is_slide {
                continue;
            }
            let target = resolve_part_target(part, &rel.target);
            if !kept_parts.contains(target.as_str()) {
                return Err(format!(
                    "internal slide link on {part} has slide relationship {} targeting slide {target} that is not kept by the reorder",
                    rel.id
                ));
            }
        }
        if !xml.contains("hlinksldjump") && !xml.contains("hlinkshowjump") {
            continue;
        }
        let slide_document = Document::parse(&xml)
            .map_err(|error| format!("slide {part} is unreadable for internal links: {error}"))?;
        for element in &slide_document.elements {
            if element.local != "hlinkClick" && element.local != "hlinkMouseOver" {
                continue;
            }
            let action = attr_unprefixed(element, "action")
                .or_else(|| attr_any_local(element, "action"))
                .unwrap_or("");
            let lower = action.to_ascii_lowercase();
            if !lower.contains("hlinksldjump") && !lower.contains("hlinkshowjump") {
                continue;
            }
            let Some(relationship_id) = attr_in_ns(element, "id", OFFICE_REL_NS)
                .or_else(|| attr_any_local(element, "id"))
            else {
                return Err(format!(
                    "internal slide link on {part} has no relationship id"
                ));
            };
            let Some(rel) = slide_relationships
                .iter()
                .find(|rel| rel.id == relationship_id.trim())
            else {
                return Err(format!(
                    "internal slide link on {part} references missing relationship {relationship_id}"
                ));
            };
            if !rel.is_slide {
                return Err(format!(
                    "internal slide link on {part} relationship {relationship_id} is not a slide target"
                ));
            }
            let target = resolve_part_target(part, &rel.target);
            if !kept_parts.contains(target.as_str()) {
                return Err(format!(
                    "internal slide link on {part} targets slide {target} that is not kept by the reorder"
                ));
            }
        }
    }
    Ok(rewritten)
}
