//! #4851 — server-side named section model backed by the shared planner.

use botslides_core::sections::{validate_groups, SectionGroup};
use crate::types::{PresentationSection, Slide};

fn order_from_slides(slides: &[Slide]) -> Vec<String> {
    slides
        .iter()
        .enumerate()
        .map(|(index, slide)| {
            if slide.id.trim().is_empty() {
                format!("s:{index}")
            } else {
                slide.id.clone()
            }
        })
        .collect()
}

fn section_starts<'a>(
    order: &[String],
    sections: &'a [PresentationSection],
) -> Result<Vec<(usize, &'a PresentationSection)>, String> {
    let mut starts = Vec::with_capacity(sections.len());
    let mut ids = std::collections::BTreeSet::new();
    for section in sections {
        if section.id.trim().is_empty() {
            return Err("invalid-section-id".into());
        }
        if !ids.insert(section.id.clone()) {
            return Err("duplicate-section-id".into());
        }
        if section.name.trim().is_empty() {
            return Err("empty-section-name".into());
        }
        let start = match section
            .start_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
        {
            Some(key) => order
                .iter()
                .position(|candidate| candidate == key)
                .ok_or_else(|| "unknown-slide-id".to_string())?,
            None => {
                if section.start >= order.len() {
                    return Err("unknown-slide-id".into());
                }
                section.start
            }
        };
        if starts.iter().any(|(existing, _)| *existing == start) {
            return Err("duplicate-slide-id".into());
        }
        starts.push((start, section));
    }
    starts.sort_by_key(|(start, _)| *start);
    Ok(starts)
}

fn groups_from_boundaries(
    order: &[String],
    sections: &[PresentationSection],
) -> Result<Vec<SectionGroup>, String> {
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    if order.is_empty() {
        return Err("incomplete-sections".into());
    }
    let starts = section_starts(order, sections)?;
    if starts.first().map(|(start, _)| *start) != Some(0) {
        return Err("incomplete-sections".into());
    }
    let mut groups = Vec::with_capacity(starts.len());
    for (position, (start, section)) in starts.iter().enumerate() {
        let end = starts
            .get(position + 1)
            .map(|(next, _)| *next)
            .unwrap_or(order.len());
        if end <= *start {
            return Err("empty-section".into());
        }
        groups.push(SectionGroup {
            id: section.id.clone(),
            name: section.name.trim().to_string(),
            slide_ids: order[*start..end].to_vec(),
        });
    }
    Ok(groups)
}

fn groups_explicit(
    order: &[String],
    sections: &[PresentationSection],
) -> Result<Vec<SectionGroup>, String> {
    let groups: Vec<SectionGroup> = sections
        .iter()
        .map(|section| SectionGroup {
            id: section.id.clone(),
            name: section.name.trim().to_string(),
            slide_ids: section.slide_ids.clone(),
        })
        .collect();
    validate_groups(order, &groups)
}

fn to_sections(order: &[String], groups: &[SectionGroup]) -> Vec<PresentationSection> {
    groups
        .iter()
        .map(|group| {
            let start = group
                .slide_ids
                .first()
                .and_then(|first| order.iter().position(|slide| slide == first))
                .unwrap_or(0);
            PresentationSection {
                id: group.id.clone(),
                name: group.name.clone(),
                start,
                start_key: group.slide_ids.first().cloned(),
                slide_ids: group.slide_ids.clone(),
            }
        })
        .collect()
}

fn normalize_groups(
    slides: &[Slide],
    sections: &[PresentationSection],
    prefer_boundaries: bool,
) -> Result<Vec<PresentationSection>, String> {
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    let order = order_from_slides(slides);
    let explicit = !prefer_boundaries && sections.iter().all(|section| !section.slide_ids.is_empty());
    let groups = if explicit {
        groups_explicit(&order, sections)?
    } else {
        let boundary_groups = groups_from_boundaries(&order, sections)?;
        validate_groups(&order, &boundary_groups)?
    };
    Ok(to_sections(&order, &groups))
}

/// Validates and normalizes a client-supplied section list against the final
/// slides. Explicit `slide_ids` are authoritative when present; otherwise the
/// stable boundaries are expanded to contiguous membership.
pub fn normalize_requested(
    slides: &[Slide],
    sections: &[PresentationSection],
) -> Result<Vec<PresentationSection>, String> {
    normalize_groups(slides, sections, false)
}

/// Re-derives membership from the stable boundaries after the deck's slide
/// order changed, so a moved slide joins the section owning its new range.
pub fn normalize_after_reorder(
    slides: &[Slide],
    sections: &[PresentationSection],
) -> Result<Vec<PresentationSection>, String> {
    normalize_groups(slides, sections, true)
}

/// Re-derives sections after a slide was inserted. A slide inserted at the
/// head expands the first section; elsewhere it joins the range it lands in.
pub fn after_insert(
    slides_after: &[Slide],
    sections: &[PresentationSection],
    inserted_index: usize,
    inserted_id: &str,
) -> Result<Vec<PresentationSection>, String> {
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    let mut adjusted: Vec<PresentationSection> = sections
        .iter()
        .map(|section| PresentationSection {
            id: section.id.clone(),
            name: section.name.clone(),
            start: section.start,
            start_key: section.start_key.clone(),
            slide_ids: Vec::new(),
        })
        .collect();
    if inserted_index == 0 {
        if let Some(first) = adjusted.first_mut() {
            first.start = 0;
            first.start_key = Some(inserted_id.to_string());
        }
    }
    normalize_after_reorder(slides_after, &adjusted)
}

/// Re-derives sections after deleting one slide. A section whose last member
/// was deleted is removed explicitly; its inverse is represented by the caller
/// when undo restores the slide.
pub fn after_delete(
    slides_before: &[Slide],
    slides_after: &[Slide],
    sections: &[PresentationSection],
    removed_id: &str,
) -> Result<Vec<PresentationSection>, String> {
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    let before_order = order_from_slides(slides_before);
    let after_order = order_from_slides(slides_after);
    let old_groups = if sections.iter().all(|section| !section.slide_ids.is_empty()) {
        groups_explicit(&before_order, sections)?
    } else {
        validate_groups(&before_order, &groups_from_boundaries(&before_order, sections)?)?
    };
    let mut new_groups = Vec::new();
    for group in old_groups {
        let slides: Vec<String> = group
            .slide_ids
            .into_iter()
            .filter(|slide| slide != removed_id)
            .collect();
        if !slides.is_empty() {
            new_groups.push(SectionGroup {
                id: group.id,
                name: group.name,
                slide_ids: slides,
            });
        }
    }
    if new_groups.is_empty() {
        return Ok(Vec::new());
    }
    let validated = validate_groups(&after_order, &new_groups)?;
    Ok(to_sections(&after_order, &validated))
}

/// Re-derives sections after any structural slide change (add, delete,
/// duplicate or reorder).
pub fn sync_after_structural_change(
    slides: &[Slide],
    sections: &[PresentationSection],
) -> Result<Vec<PresentationSection>, String> {
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    normalize_after_reorder(slides, sections)
}
