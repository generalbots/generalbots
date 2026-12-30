//! #4851 / #4776 — shared section membership planner (native server + WASM worker).
//!
//! Sections are ordered groups of stable slide IDs. Each section's membership
//! follows presentation order and may be non-contiguous when a slide is moved
//! between sections (PowerPoint keeps that shape). One edit is applied
//! atomically and returns the updated groups, membership lookup and the
//! inverse edit. Validation is fail-closed: unknown or duplicate slide IDs,
//! duplicate section IDs, out-of-order membership and incomplete coverage
//! never change the order.

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SectionGroup {
    pub id: String,
    pub name: String,
    #[serde(default, alias = "slides", alias = "slideIds")]
    pub slide_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct EditInput {
    #[serde(default)]
    op: String,
    #[serde(default)]
    slide_id: Option<String>,
    #[serde(default)]
    section_id: Option<String>,
    #[serde(default)]
    to_section: Option<String>,
    #[serde(default)]
    to_index: Option<usize>,
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    section_name: Option<String>,
    #[serde(default)]
    section_index: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlanInput {
    #[serde(default)]
    order: Option<Vec<String>>,
    #[serde(default)]
    sections: Vec<SectionGroup>,
    edit: EditInput,
}

fn non_empty<'a>(value: Option<&'a str>) -> Result<&'a str, String> {
    let trimmed = value.unwrap_or("").trim();
    if trimmed.is_empty() {
        Err("invalid-edit".into())
    } else {
        Ok(trimmed)
    }
}

fn derive_order(sections: &[SectionGroup]) -> Vec<String> {
    sections
        .iter()
        .flat_map(|section| section.slide_ids.iter().cloned())
        .collect()
}

fn validate(order: Option<&[String]>, sections: &[SectionGroup]) -> Result<Vec<String>, String> {
    let derived = derive_order(sections);
    let order = match order {
        Some(order) => order.to_vec(),
        None => derived.clone(),
    };
    let mut order_seen = BTreeSet::new();
    for slide in &order {
        if slide.trim().is_empty() {
            return Err("invalid-slide-id".into());
        }
        if !order_seen.insert(slide.clone()) {
            return Err("duplicate-slide-id".into());
        }
    }
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    for (index, slide) in order.iter().enumerate() {
        positions.insert(slide.as_str(), index);
    }
    let mut section_ids = BTreeSet::new();
    let mut seen_slides = BTreeSet::new();
    let mut previous_start: Option<usize> = None;
    for section in sections {
        if section.id.trim().is_empty() {
            return Err("invalid-section-id".into());
        }
        if !section_ids.insert(section.id.clone()) {
            return Err("duplicate-section-id".into());
        }
        if section.name.trim().is_empty() {
            return Err("empty-section-name".into());
        }
        if section.slide_ids.is_empty() {
            return Err("empty-section".into());
        }
        let mut previous_position: Option<usize> = None;
        for slide in &section.slide_ids {
            if slide.trim().is_empty() {
                return Err("invalid-slide-id".into());
            }
            if !order_seen.contains(slide) {
                return Err("unknown-slide-id".into());
            }
            if !seen_slides.insert(slide.clone()) {
                return Err("duplicate-slide-id".into());
            }
            let position = positions.get(slide.as_str()).copied().unwrap_or(0);
            if previous_position.is_some_and(|previous| position <= previous) {
                return Err("section-order-mismatch".into());
            }
            previous_position = Some(position);
        }
        let start = section
            .slide_ids
            .first()
            .and_then(|slide| positions.get(slide.as_str()).copied())
            .unwrap_or(0);
        if previous_start.is_some_and(|previous| start <= previous) {
            return Err("section-order-mismatch".into());
        }
        previous_start = Some(start);
    }
    // PowerPoint sections can be non-contiguous when a slide is moved into a
    // later section; each section's own list must still follow presentation
    // order, but the flattened list does not have to equal the order.
    if order_seen.iter().any(|slide| !seen_slides.contains(slide)) {
        return Err("incomplete-sections".into());
    }
    Ok(order)
}

fn membership(sections: &[SectionGroup]) -> Map<String, Value> {
    let mut map = Map::new();
    for section in sections {
        for (index, slide) in section.slide_ids.iter().enumerate() {
            map.insert(
                slide.clone(),
                json!({"section_id": section.id, "index": index}),
            );
        }
    }
    map
}

fn find_slide(sections: &[SectionGroup], slide_id: &str) -> Option<(usize, usize)> {
    sections.iter().enumerate().find_map(|(section_index, section)| {
        section
            .slide_ids
            .iter()
            .position(|slide| slide == slide_id)
            .map(|slide_index| (section_index, slide_index))
    })
}

fn section_position(sections: &[SectionGroup], id: &str) -> Result<usize, String> {
    sections
        .iter()
        .position(|section| section.id == id)
        .ok_or_else(|| "unknown-section-id".to_string())
}

fn target_section(edit: &EditInput) -> Result<String, String> {
    let raw = edit
        .section_id
        .as_deref()
        .or(edit.to_section.as_deref())
        .unwrap_or("");
    if raw.trim().is_empty() {
        Err("invalid-edit".into())
    } else {
        Ok(raw.trim().to_string())
    }
}

fn requested_index(edit: &EditInput, fallback: usize) -> usize {
    edit.to_index.or(edit.index).unwrap_or(fallback)
}

fn ensure_section(
    sections: &mut Vec<SectionGroup>,
    id: &str,
    name: Option<&str>,
    index: Option<usize>,
) -> Result<usize, String> {
    if let Some(position) = sections.iter().position(|section| section.id == id) {
        return Ok(position);
    }
    let Some(name) = name.map(str::trim).filter(|value| !value.is_empty()) else {
        return Err("unknown-section-id".into());
    };
    let at = index.unwrap_or(sections.len());
    if at > sections.len() {
        return Err("invalid-index".into());
    }
    sections.insert(
        at,
        SectionGroup {
            id: id.to_string(),
            name: name.to_string(),
            slide_ids: Vec::new(),
        },
    );
    Ok(at)
}

fn apply_edit(sections: &mut Vec<SectionGroup>, edit: &EditInput) -> Result<Value, String> {
    match edit.op.trim() {
        "validate" | "validate_sections" => Ok(Value::Null),
        "rename_section" | "rename" => {
            let section_id = non_empty(Some(
                edit.section_id
                    .as_deref()
                    .or(edit.to_section.as_deref())
                    .unwrap_or(""),
            ))?;
            let name = non_empty(edit.name.as_deref())?.to_string();
            let position = section_position(sections, section_id)?;
            let previous = sections[position].name.clone();
            sections[position].name = name;
            Ok(json!({"op": "rename_section", "section_id": section_id, "name": previous}))
        }
        "move_slide" | "move" => {
            let slide_id = non_empty(edit.slide_id.as_deref())?.to_string();
            let target = target_section(edit)?;
            let (source_section, source_index) =
                find_slide(sections, &slide_id).ok_or_else(|| "unknown-slide-id".to_string())?;
            let target_index = section_position(sections, &target)?;
            let same = source_section == target_index;
            let requested = requested_index(
                edit,
                if same {
                    source_index
                } else {
                    sections[target_index].slide_ids.len()
                },
            );
            if same {
                let length = sections[source_section].slide_ids.len();
                if requested >= length {
                    return Err("invalid-index".into());
                }
                let slide = sections[source_section].slide_ids.remove(source_index);
                sections[source_section].slide_ids.insert(requested, slide);
                return Ok(json!({
                    "op": "move_slide", "slide_id": slide_id,
                    "section_id": target, "to_index": source_index
                }));
            }
            if requested > sections[target_index].slide_ids.len() {
                return Err("invalid-index".into());
            }
            let source_id = sections[source_section].id.clone();
            let source_name = sections[source_section].name.clone();
            let slide = sections[source_section]
                .slide_ids
                .remove(source_index);
            let mut removed_section = false;
            let mut moved_target = target_index;
            if sections[source_section].slide_ids.is_empty() {
                sections.remove(source_section);
                removed_section = true;
                if source_section < moved_target {
                    moved_target -= 1;
                }
            }
            sections[moved_target].slide_ids.insert(requested, slide);
            let mut inverse = json!({
                "op": "move_slide", "slide_id": slide_id,
                "section_id": source_id, "to_index": source_index
            });
            if removed_section {
                inverse["section_name"] = json!(source_name);
                inverse["section_index"] = json!(source_section);
            }
            Ok(inverse)
        }
        "insert_slide" | "insert" => {
            let slide_id = non_empty(edit.slide_id.as_deref())?.to_string();
            if find_slide(sections, &slide_id).is_some() {
                return Err("duplicate-slide-id".into());
            }
            let target = target_section(edit)?;
            let target_index = ensure_section(
                sections,
                &target,
                edit.section_name.as_deref(),
                edit.section_index,
            )?;
            let requested = requested_index(edit, sections[target_index].slide_ids.len());
            if requested > sections[target_index].slide_ids.len() {
                return Err("invalid-index".into());
            }
            sections[target_index]
                .slide_ids
                .insert(requested, slide_id.clone());
            Ok(json!({"op": "delete_slide", "slide_id": slide_id}))
        }
        "delete_slide" | "delete" => {
            let slide_id = non_empty(edit.slide_id.as_deref())?.to_string();
            let (section_index, slide_index) =
                find_slide(sections, &slide_id).ok_or_else(|| "unknown-slide-id".to_string())?;
            let section_id = sections[section_index].id.clone();
            let section_name = sections[section_index].name.clone();
            sections[section_index].slide_ids.remove(slide_index);
            let mut removed_section = false;
            if sections[section_index].slide_ids.is_empty() {
                sections.remove(section_index);
                removed_section = true;
            }
            let mut inverse = json!({
                "op": "insert_slide", "slide_id": slide_id,
                "section_id": section_id, "to_index": slide_index
            });
            if removed_section {
                inverse["section_name"] = json!(section_name);
                inverse["section_index"] = json!(section_index);
            }
            Ok(inverse)
        }
        "add_section" | "split_section" => {
            let name = non_empty(edit.name.as_deref())?.to_string();
            let slide_id = non_empty(edit.slide_id.as_deref())?.to_string();
            let (section_index, slide_index) =
                find_slide(sections, &slide_id).ok_or_else(|| "unknown-slide-id".to_string())?;
            if slide_index == 0 {
                return Err("empty-section".into());
            }
            let id = edit
                .section_id
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("section-{}", sections.len() + 1));
            if sections.iter().any(|section| section.id == id) {
                return Err("duplicate-section-id".into());
            }
            let tail = sections[section_index].slide_ids.split_off(slide_index);
            sections.insert(
                section_index + 1,
                SectionGroup {
                    id: id.clone(),
                    name,
                    slide_ids: tail,
                },
            );
            Ok(json!({"op": "remove_section", "section_id": id}))
        }
        "remove_section" | "merge_section" => {
            let section_id = target_section(edit)?;
            let position = section_position(sections, &section_id)?;
            if sections.len() <= 1 {
                return Err("last-section".into());
            }
            let old_name = sections[position].name.clone();
            let first_slide = sections[position].slide_ids.first().cloned();
            let slides = sections.remove(position);
            let destination = if position > 0 { position - 1 } else { 0 };
            sections[destination].slide_ids.extend(slides.slide_ids);
            let mut inverse = json!({
                "op": "add_section", "section_id": section_id,
                "name": old_name, "slide_id": first_slide.clone()
            });
            if first_slide.is_none() {
                inverse = Value::Null;
            }
            Ok(inverse)
        }
        "move_section" => {
            let section_id = target_section(edit)?;
            let position = section_position(sections, &section_id)?;
            let requested = requested_index(edit, position);
            if requested >= sections.len() {
                return Err("invalid-index".into());
            }
            if requested != position {
                let section = sections.remove(position);
                sections.insert(requested, section);
            }
            Ok(json!({"op": "move_section", "section_id": section_id, "to_index": position}))
        }
        _ => Err("unsupported-operation".into()),
    }
}

/// Applies one section membership edit and returns the updated ordered groups,
/// membership lookup and inverse edit. Every failure leaves the input untouched.
pub fn plan_section_membership(input: Value) -> Result<Value, String> {
    let parsed: PlanInput = serde_json::from_value(input).map_err(|_| "invalid-request")?;
    let mut sections = parsed.sections;
    let initial_order = parsed.order;
    validate(initial_order.as_deref(), &sections)?;
    let op = parsed.edit.op.trim().to_string();
    let inverse = apply_edit(&mut sections, &parsed.edit)?;
    // Validation and renames never reorder the deck. Non-contiguous sections
    // cannot be flattened to recover the presentation order, so keep the
    // caller's order for those no-reorder edits.
    let order = if matches!(
        op.as_str(),
        "validate" | "validate_sections" | "rename_section" | "rename"
    ) {
        validate(initial_order.as_deref(), &sections)?
    } else {
        validate(None, &sections)?
    };
    let groups: Vec<Value> = sections
        .iter()
        .map(|section| {
            json!({
                "id": &section.id,
                "name": &section.name,
                "slide_ids": &section.slide_ids
            })
        })
        .collect();
    Ok(json!({
        "order": order,
        "sections": groups,
        "membership": membership(&sections),
        "inverse": inverse
    }))
}

/// Worker/native dispatch entry point used by `botslides-core::process`.
pub fn dispatch(input: Value) -> Result<Value, String> {
    plan_section_membership(input)
}

/// Validates an ordered section list and returns the normalized groups.
pub fn validate_groups(
    order: &[String],
    sections: &[SectionGroup],
) -> Result<Vec<SectionGroup>, String> {
    validate(Some(order), sections)?;
    Ok(sections.to_vec())
}
