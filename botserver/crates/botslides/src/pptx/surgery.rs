//! Slide add/delete by package surgery (#3268).
//!
//! Adding a slide writes a fresh `ppt/slides/slideN.xml` (plus a relationship
//! part that follows a neighbouring slide's layout) and wires it into
//! `ppt/presentation.xml` (`p:sldIdLst` + the id allocator),
//! `ppt/_rels/presentation.xml.rels` and `[Content_Types].xml`. Deleting a slide
//! drops the same five things in reverse and also removes the notes page the
//! slide references.
//!
//! Both operations are expressed as the final slide order plus the parts to add
//! and drop, and they go through
//! [`crate::ooxml::package::rewrite_package_editing`], so every part that is
//! not named here keeps its exact bytes.

use std::collections::HashSet;

use crate::ooxml::notes::notes_part;
use crate::ooxml::package::{
    part_names, read_part_bytes, read_part_text, rewrite_package_editing, PackageEdits,
};

use super::surgery_parts::{
    add_content_type, layout_target, next_relationship_id, next_slide_id, rebuild_relationships,
    relationships, remove_content_type, replace_slide_ids, slide_id_entries, slide_rels_xml,
    SLIDE_CONTENT_TYPE,
};

const PRESENTATION: &str = "ppt/presentation.xml";
const PRESENTATION_RELS: &str = "ppt/_rels/presentation.xml.rels";
const CONTENT_TYPES: &str = "[Content_Types].xml";

/// A slide the editor model holds and the package does not.
pub struct NewSlide<'a> {
    /// Model index, for logging and report messages.
    pub model_index: usize,
    /// The slide part XML to write.
    pub xml: &'a str,
    /// The layout relationship copied from a neighbouring slide, when the deck
    /// has one. A slide without a layout is still valid OOXML.
    pub layout_target: Option<String>,
}

/// Everything a slide add/delete needs: the final presentation order, the fresh
/// parts and the parts to drop.
pub struct SlideChanges<'a> {
    /// Final order. `Some(part)` keeps an existing slide part; `None` takes the
    /// next entry of `new_slides`, in order.
    pub order: Vec<Option<&'a str>>,
    pub new_slides: Vec<NewSlide<'a>>,
    /// Existing slide parts removed from the deck.
    pub removed: Vec<&'a str>,
}

impl SlideChanges<'_> {
    pub fn is_empty(&self) -> bool {
        self.order.is_empty() && self.new_slides.is_empty() && self.removed.is_empty()
    }
}

/// The package after the surgery, plus the parts it created.
pub struct AppliedSlides {
    pub bytes: Vec<u8>,
    /// `(model index, part)` for every slide part that was written fresh, so the
    /// caller can address it again (a new slide that also gained speaker notes).
    pub created: Vec<(usize, String)>,
}

/// Applies the structural change to the package.
pub fn apply_slide_changes(original: &[u8], changes: &SlideChanges) -> Result<Vec<u8>, String> {
    Ok(apply_slide_changes_tracked(original, changes)?.bytes)
}

/// Applies the structural change and reports which parts it created.
pub fn apply_slide_changes_tracked(
    original: &[u8],
    changes: &SlideChanges,
) -> Result<AppliedSlides, String> {
    if changes.is_empty() {
        return Ok(AppliedSlides {
            bytes: original.to_vec(),
            created: Vec::new(),
        });
    }
    let Some(presentation) = read_part_text(original, PRESENTATION)? else {
        return Err("the package has no ppt/presentation.xml".to_string());
    };
    let Some(rels) = read_part_text(original, PRESENTATION_RELS)? else {
        return Err("the package has no presentation relationship part".to_string());
    };
    let Some(content_types) = read_part_text(original, CONTENT_TYPES)? else {
        return Err("the package has no [Content_Types].xml".to_string());
    };

    let existing_names: HashSet<String> = part_names(original)?.into_iter().collect();
    let mut next_part = highest_slide_number(&existing_names).saturating_add(1);
    let mut next_rel = next_relationship_id(&rels);
    let mut next_id = next_slide_id(&presentation);
    let entries = relationships(&rels);
    let removed_names: HashSet<&str> = changes.removed.iter().copied().collect();

    // Build the new slide list in final order, keeping every kept slide's raw
    // `<p:sldId>` tag and relationship id exactly as they were.
    let mut removed_rids: HashSet<String> = HashSet::new();
    for entry in &entries {
        if entry.is_slide && removed_names.contains(target_part(&entry.target).as_str()) {
            removed_rids.insert(entry.id.clone());
        }
    }

    let mut tags: Vec<String> = Vec::with_capacity(changes.order.len());
    let mut new_relations: Vec<(String, String)> = Vec::new();
    let mut new_parts: Vec<(String, String, Option<String>)> = Vec::new();
    let mut created: Vec<(usize, String)> = Vec::new();
    let mut new_index = 0usize;
    for slot in &changes.order {
        match slot {
            Some(part) => {
                let Some(entry) = entries
                    .iter()
                    .find(|entry| entry.is_slide && target_part(&entry.target) == *part)
                else {
                    return Err(format!("{part} has no presentation relationship"));
                };
                let Some(sld_id) = slide_id_entries(&presentation)
                    .into_iter()
                    .find(|sld_id| sld_id.rid == entry.id)
                else {
                    return Err(format!("{part} has no p:sldId entry"));
                };
                tags.push(sld_id.tag);
            }
            None => {
                let Some(new_slide) = changes.new_slides.get(new_index) else {
                    return Err("the slide order asks for a new slide that was not provided".to_string());
                };
                new_index += 1;
                let part = format!("ppt/slides/slide{next_part}.xml");
                next_part = next_part.saturating_add(1);
                let rid = next_rel.clone();
                next_rel = increment_rid(&rid);
                let target = format!(
                    "slides/{}",
                    part.rsplit('/').next().unwrap_or(part.as_str())
                );
                new_relations.push((rid.clone(), target));
                tags.push(format!("<p:sldId id=\"{next_id}\" r:id=\"{rid}\"/>"));
                next_id = next_id.saturating_add(1);
                created.push((new_slide.model_index, part.clone()));
                new_parts.push((part, new_slide.xml.to_string(), new_slide.layout_target.clone()));
            }
        }
    }

    // Relationships: keep every non-slide relationship and every slide that
    // survived; drop the removed slides; append the fresh ones.
    let keep: Vec<&str> = entries
        .iter()
        .filter(|entry| !entry.is_slide || !removed_rids.contains(&entry.id))
        .map(|entry| entry.tag.as_str())
        .collect();
    let rebuilt_rels = rebuild_relationships(&rels, &keep, &new_relations);
    let rebuilt_presentation = replace_slide_ids(&presentation, &tags)?;

    // Content types: drop the removed slides (and their notes pages), add the
    // fresh slide parts.
    let mut rebuilt_types = content_types;
    let mut dropped_parts: Vec<String> = Vec::new();
    for part in &changes.removed {
        dropped_parts.push((*part).to_string());
        dropped_parts.push(rels_part_name(part));
        if let Some(notes) = slide_notes_part(original, part) {
            dropped_parts.push(rels_part_name(&notes));
            dropped_parts.push(notes);
        }
    }
    for part in &dropped_parts {
        if existing_names.contains(part) {
            rebuilt_types = remove_content_type(&rebuilt_types, part);
        }
    }
    for (part, _, _) in &new_parts {
        rebuilt_types = add_content_type(&rebuilt_types, part, SLIDE_CONTENT_TYPE);
    }
    // Assemble the package edit.
    let mut edits = PackageEdits::new();
    edits.put(PRESENTATION, rebuilt_presentation.into_bytes());
    edits.put(PRESENTATION_RELS, rebuilt_rels.into_bytes());
    edits.put(CONTENT_TYPES, rebuilt_types.into_bytes());
    for part in &dropped_parts {
        if existing_names.contains(part) {
            edits.remove(part);
        }
    }
    for (part, xml, layout) in &new_parts {
        edits.add(part, xml.as_bytes().to_vec());
        if let Some(layout) = layout {
            edits.add(&rels_part_name(part), slide_rels_xml(layout).into_bytes());
        }
    }

    let bytes = rewrite_package_editing(original, &edits)?;
    Ok(AppliedSlides { bytes, created })
}

/// `slides/slide3.xml` → `ppt/slides/slide3.xml`.
fn target_part(target: &str) -> String {
    let target = target.trim_start_matches('/');
    if let Some(rest) = target.strip_prefix("slides/") {
        format!("ppt/slides/{rest}")
    } else if target.starts_with("ppt/") {
        target.to_string()
    } else {
        format!("ppt/{target}")
    }
}

/// `ppt/slides/slide3.xml` → `ppt/slides/_rels/slide3.xml.rels`.
fn rels_part_name(part: &str) -> String {
    let base = part.rsplit('/').next().unwrap_or(part);
    match part.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/_rels/{base}.rels"),
        None => format!("_rels/{base}.rels"),
    }
}

fn highest_slide_number(existing: &HashSet<String>) -> usize {
    existing
        .iter()
        .filter_map(|name| {
            let base = name.strip_prefix("ppt/slides/slide")?;
            let number = base.strip_suffix(".xml")?;
            number.parse::<usize>().ok()
        })
        .max()
        .unwrap_or(0)
}

fn increment_rid(rid: &str) -> String {
    let number = rid
        .strip_prefix("rId")
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    format!("rId{}", number.saturating_add(1))
}

/// The notes page of a slide part, read from its relationship part.
fn slide_notes_part(original: &[u8], part: &str) -> Option<String> {
    let rels = read_part_bytes(original, &rels_part_name(part)).ok()??;
    let rels = String::from_utf8_lossy(&rels);
    notes_part(&rels, part)
}

/// The layout relationship of the first slide that has one, so a new slide
/// follows a layout the deck really ships.
pub fn inherited_layout(original: &[u8], part: &str) -> Option<String> {
    let rels = read_part_text(original, &rels_part_name(part)).ok()??;
    layout_target(&rels)
}

#[cfg(test)]
#[path = "surgery_tests.rs"]
mod surgery_tests;
