//! #4851 — write p14:sectionLst into a preserved PPTX package while keeping
//! every unrelated presentation extension byte-identical.

use botslides_core::sections::{validate_groups, SectionGroup};
use crate::ooxml::xml::{element_matches, Document, PRESENTATION_NS};
use crate::ooxml::{read_part_text, rewrite_package};
use crate::types::PresentationSection;

use super::order::SlideRef;
use super::static_parts::{section_guid, SECTION_LIST_EXT_URI, SECTION_LIST_NS};

const PRESENTATION: &str = "ppt/presentation.xml";

fn groups_for_refs(
    refs: &[SlideRef],
    sections: &[PresentationSection],
) -> Result<Vec<SectionGroup>, String> {
    let order: Vec<String> = refs.iter().map(SlideRef::key).collect();
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    if order.is_empty() {
        return Err("incomplete-sections".into());
    }
    let groups: Vec<SectionGroup> = if sections.iter().all(|section| !section.slide_ids.is_empty()) {
        sections
            .iter()
            .map(|section| SectionGroup {
                id: section.id.clone(),
                name: section.name.trim().to_string(),
                slide_ids: section.slide_ids.clone(),
            })
            .collect()
    } else {
        let mut starts: Vec<(usize, &PresentationSection)> = Vec::with_capacity(sections.len());
        for section in sections {
            if section.name.trim().is_empty() {
                return Err("empty-section-name".into());
            }
            let start = if let Some(key) = section
                .start_key
                .as_deref()
                .map(str::trim)
                .filter(|key| !key.is_empty())
            {
                order
                    .iter()
                    .position(|candidate| candidate == key)
                    .ok_or_else(|| "unknown-slide-id".to_string())?
            } else if section.start < order.len() {
                section.start
            } else {
                return Err("unknown-slide-id".into());
            };
            starts.push((start, section));
        }
        starts.sort_by_key(|(start, _)| *start);
        if starts.first().map(|(start, _)| *start) != Some(0) {
            return Err("incomplete-sections".into());
        }
        let mut out = Vec::with_capacity(starts.len());
        for (position, (start, section)) in starts.iter().enumerate() {
            let end = starts
                .get(position + 1)
                .map(|(next, _)| *next)
                .unwrap_or(order.len());
            if end <= *start {
                return Err("empty-section".into());
            }
            out.push(SectionGroup {
                id: section.id.clone(),
                name: section.name.trim().to_string(),
                slide_ids: order[*start..end].to_vec(),
            });
        }
        out
    };
    validate_groups(&order, &groups)
}

fn section_ext_xml(refs: &[SlideRef], sections: &[PresentationSection]) -> Result<String, String> {
    let groups = groups_for_refs(refs, sections)?;
    let mut by_key: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for (index, slide) in refs.iter().enumerate() {
        let persistent = slide
            .presentation_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| (index + 1).to_string());
        by_key.insert(slide.key(), persistent);
    }
    let mut body = String::new();
    for (position, group) in groups.iter().enumerate() {
        let name = super::export::xml_escape(group.name.trim());
        let guid = section_guid(&group.id, &group.name, position);
        body.push_str(&format!(
            "<p14:section name=\"{name}\" id=\"{guid}\"><p14:sldIdLst>"
        ));
        for slide in &group.slide_ids {
            let id = by_key
                .get(slide)
                .ok_or_else(|| "unknown-slide-id".to_string())?;
            body.push_str(&format!("<p14:sldId id=\"{}\"/>", super::export::xml_escape(id)));
        }
        body.push_str("</p14:sldIdLst></p14:section>");
    }
    if body.is_empty() {
        return Err("incomplete-sections".into());
    }
    Ok(format!(
        "<p:ext uri=\"{SECTION_LIST_EXT_URI}\"><p14:sectionLst xmlns:p14=\"{SECTION_LIST_NS}\">{body}</p14:sectionLst></p:ext>"
    ))
}

fn replace_section_ext(
    document: &Document,
    xml: &str,
    root_index: usize,
    ext_xml: &str,
) -> Result<String, String> {
    let root = document
        .element(root_index)
        .ok_or_else(|| "ppt/presentation.xml root is missing".to_string())?;
    let prefix = if root.prefix.is_empty() {
        "p".to_string()
    } else {
        root.prefix.clone()
    };
    let ext_xml = if prefix == "p" {
        ext_xml.to_string()
    } else {
        ext_xml.replacen("<p:ext ", &format!("<{prefix}:ext "), 1)
            .replacen("</p:ext>", &format!("</{prefix}:ext>"), 1)
    };
    let section_lists: Vec<usize> = document
        .descendants(root_index)
        .into_iter()
        .filter(|(_, element)| {
            element.local == "sectionLst"
                && element
                    .namespace
                    .as_deref()
                    .map_or(true, |ns| ns == SECTION_LIST_NS)
        })
        .map(|(index, _)| index)
        .collect();
    if section_lists.len() > 1 {
        return Err("presentation.xml has more than one section list".into());
    }
    if let Some(&list_index) = section_lists.first() {
        let mut cursor = list_index;
        let mut ext_index = None;
        while let Some(parent) = document.element(cursor).and_then(|element| element.parent) {
            if document
                .element(parent)
                .is_some_and(|element| element.local == "ext")
            {
                ext_index = Some(parent);
                break;
            }
            cursor = parent;
        }
        let Some(ext_index) = ext_index else {
            return Err("presentation.xml sectionLst is not inside p:ext".into());
        };
        let ext = document
            .element(ext_index)
            .ok_or_else(|| "presentation.xml extension is unreadable".to_string())?;
        let mut out = String::with_capacity(xml.len() + ext_xml.len());
        out.push_str(&xml[..ext.start]);
        out.push_str(&ext_xml);
        out.push_str(&xml[ext.end..]);
        return Ok(out);
    }
    let ext_list = document
        .children(root_index)
        .find(|(_, element)| {
            element_matches(element, "extLst", PRESENTATION_NS) || element.local == "extLst"
        });
    if let Some((_, list)) = ext_list {
        if list.self_closing {
            let mut out = String::with_capacity(xml.len() + ext_xml.len() + 32);
            let insert_at = list.end.saturating_sub(2);
            out.push_str(&xml[..insert_at]);
            out.push_str(&format!(">{ext_xml}</{}>", list.qname));
            out.push_str(&xml[list.end..]);
            return Ok(out);
        }
        let close = list
            .close_start
            .ok_or_else(|| "presentation.xml extLst has no close tag".to_string())?;
        let mut out = String::with_capacity(xml.len() + ext_xml.len());
        out.push_str(&xml[..close]);
        out.push_str(&ext_xml);
        out.push_str(&xml[close..]);
        return Ok(out);
    }
    let close = root
        .close_start
        .ok_or_else(|| "presentation.xml root is self-closing".to_string())?;
    let mut out = String::with_capacity(xml.len() + ext_xml.len() + 40);
    out.push_str(&xml[..close]);
    out.push_str(&format!("<{prefix}:extLst>{ext_xml}</{prefix}:extLst>"));
    out.push_str(&xml[close..]);
    Ok(out)
}

/// Updates only the section list extension inside presentation.xml, preserving
/// every other part and every unrelated `p:ext` entry.
pub fn presentation_xml_with_sections(
    xml: &str,
    refs: &[SlideRef],
    sections: &[PresentationSection],
) -> Result<String, String> {
    let ext_xml = section_ext_xml(refs, sections)?;
    let document = Document::parse(xml)?;
    let (root_index, _) = document
        .root_in_ns("presentation", PRESENTATION_NS)
        .ok_or_else(|| "ppt/presentation.xml has no presentation root".to_string())?;
    replace_section_ext(&document, xml, root_index, &ext_xml)
}

/// Applies the model sections to a preserved package. Returns `None` when the
/// model has no named sections or the package already carries identical XML.
pub fn apply_package_sections(
    original: &[u8],
    sections: &[PresentationSection],
) -> Result<Option<Vec<u8>>, String> {
    if sections.is_empty() {
        return Ok(None);
    }
    if package_matches_sections(original, sections)? {
        return Ok(None);
    }
    let refs = super::order::slide_order(original)?;
    let Some(xml) = read_part_text(original, PRESENTATION)? else {
        return Err("the package has no ppt/presentation.xml".to_string());
    };
    let updated = presentation_xml_with_sections(&xml, &refs, sections)?;
    if updated == xml {
        return Ok(None);
    }
    let targets = vec![PRESENTATION.to_string()];
    let bytes = rewrite_package(original, &targets, move |name, _content| {
        if name != PRESENTATION {
            return Ok(None);
        }
        Ok(Some(updated.clone().into_bytes()))
    })?;
    Ok(Some(bytes))
}

/// Reads the p14 section list from a preserved package and validates that it
/// covers every presentation slide exactly once (#4851).
pub fn sections_from_package(original: &[u8]) -> Result<Vec<PresentationSection>, String> {
    let refs = super::order::slide_order(original)?;
    let sections = super::order::slide_sections(original)?;
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    let groups = groups_for_refs(&refs, &sections)?;
    Ok(groups
        .into_iter()
        .map(|group| {
            let start = group
                .slide_ids
                .first()
                .and_then(|first| {
                    refs.iter()
                        .position(|slide| slide.key().as_str() == first.as_str())
                })
                .unwrap_or(0);
            PresentationSection {
                id: group.id,
                name: group.name,
                start,
                start_key: group.slide_ids.first().cloned(),
                slide_ids: group.slide_ids,
            }
        })
        .collect())
}

/// True when the package already carries the same section names and slide
/// memberships as the editor model.
pub fn package_matches_sections(
    original: &[u8],
    sections: &[PresentationSection],
) -> Result<bool, String> {
    let existing = sections_from_package(original)?;
    Ok(existing == sections)
}
