//! Slide add/delete by package surgery (#3268).
//!
//! Adding a slide writes a fresh `ppt/slides/slideN.xml` (plus a relationship
//! part that follows a neighbouring slide's layout) and wires it into
//! `ppt/presentation.xml` (`p:sldIdLst` + the id allocator),
//! `ppt/_rels/presentation.xml.rels` and `[Content_Types].xml`. Deleting a slide
//! drops the same five things in reverse and removes only the parts owned solely
//! by that slide (its notes page, comments, charts and unshared media).
//!
//! Both operations are expressed as the final slide order plus the parts to add
//! and drop, and they go through
//! [`crate::ooxml::package::rewrite_package_editing`], so every part that is
//! not named here keeps its exact bytes.

use std::collections::HashSet;

use crate::ooxml::package::{
    part_names, read_part_text, rewrite_package_editing, PackageEdits,
};
use crate::ooxml::xml::{
    attr_any_local, attr_in_ns, attr_unprefixed, resolve_part_target, Document, OFFICE_REL_NS,
};

use super::surgery_cleanup::owned_slide_parts;
use super::surgery_parts::{
    add_content_type, layout_target, next_relationship_id, next_slide_id, prune_custom_shows,
    rebuild_relationships, relationships, remove_content_type, replace_slide_ids, slide_id_entries,
    slide_rels_xml, SLIDE_CONTENT_TYPE,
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

    let mut seen_slots: HashSet<&str> = HashSet::new();
    for slot in &changes.order {
        if let Some(part) = slot {
            if !seen_slots.insert(*part) {
                return Err(format!("slide order repeats part {part}"));
            }
        }
    }
    let kept_parts: HashSet<&str> = changes.order.iter().filter_map(|slot| *slot).collect();
    let current_parts: Vec<String> = slide_id_entries(&presentation)
        .iter()
        .filter_map(|sld_id| {
            entries
                .iter()
                .find(|entry| entry.is_slide && entry.id == sld_id.rid)
                .map(|entry| target_part(&entry.target))
        })
        .collect();
    let requested_parts: Vec<&str> = changes.order.iter().filter_map(|slot| *slot).collect();
    let reordering = changes.new_slides.is_empty()
        && changes.removed.is_empty()
        && current_parts
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            != requested_parts;
    if reordering {
        validate_reorder_semantics(original, &presentation, &entries, &kept_parts)?;
    }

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
    let rebuilt_presentation = prune_custom_shows(&rebuilt_presentation, &removed_rids)?;

    // Content types: drop every part owned solely by the deleted slides (their
    // notes, comments, charts and unshared media included), add the fresh
    // slide parts.
    let removed_slides: Vec<String> = changes.removed.iter().map(|part| (*part).to_string()).collect();
    let dropped_parts = owned_slide_parts(original, &removed_slides, &removed_rids)?;
    let mut rebuilt_types = content_types;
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

/// Sections, custom shows and internal slide links are only allowed through a
/// reorder when every reference still resolves to a kept slide. Anything the
/// verifier cannot resolve (dangling target, missing relationship, foreign id)
/// refuses the reorder instead of silently changing its meaning.
fn validate_reorder_semantics(
    original: &[u8],
    presentation: &str,
    entries: &[super::surgery_parts::Relationship],
    kept_parts: &HashSet<&str>,
) -> Result<(), String> {
    let document = Document::parse(presentation)
        .map_err(|error| format!("presentation.xml is unreadable: {error}"))?;
    let persistent_ids: HashSet<u32> = slide_id_entries(presentation)
        .iter()
        .map(|entry| entry.id)
        .collect();
    for (index, element) in document.elements.iter().enumerate() {
        if element.local == "custShow" {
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
        if element.local == "section" || element.local == "sectionLst" {
            for (_, child) in document.descendants(index) {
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
                if !persistent_ids.contains(&id) {
                    return Err(format!(
                        "section references slide id {id} that is not in the deck"
                    ));
                }
            }
        }
    }

    for part in kept_parts {
        let part = *part;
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
    Ok(())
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

/// The layout relationship of the first slide that has one, so a new slide
/// follows a layout the deck really ships.
pub fn inherited_layout(original: &[u8], part: &str) -> Option<String> {
    let rels = read_part_text(original, &rels_part_name(part)).ok()??;
    layout_target(&rels)
}

#[cfg(test)]
#[path = "surgery_tests.rs"]
mod surgery_tests;
