//! Control-part edits for slide add/delete (#3268, #4250).
//!
//! A slide add/delete rewrites exactly three package parts — the slide list in
//! `ppt/presentation.xml`, its relationship part `ppt/_rels/presentation.xml.rels`
//! and the overrides in `[Content_Types].xml` — plus the slide's own part (and
//! its notes/owned parts on delete). Every other part is raw-copied by
//! [`crate::ooxml::package::rewrite_package_editing`].

use std::collections::HashSet;

use crate::ooxml::xml::{
    attr_any_local, attr_in_ns, attr_unprefixed, element_matches, escape_attr, Document, Element,
    OFFICE_REL_NS, PACKAGE_REL_NS, PRESENTATION_NS,
};
use crate::ooxml::scan::{attribute_text, find_open};

pub const SLIDE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
const SLIDE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
const LAYOUT_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
/// PowerPoint reserves ids below this value for the master pages.
const FIRST_SLIDE_ID: u32 = 256;

/// One `<p:sldId>` of `p:sldIdLst`, with its raw tag for byte-faithful reuse.
pub struct SlideIdEntry {
    pub id: u32,
    pub rid: String,
    pub tag: String,
}

/// One `<Relationship>` of the presentation relationship part.
pub struct Relationship {
    pub id: String,
    pub target: String,
    /// True for the relationships that address a slide part.
    pub is_slide: bool,
    pub tag: String,
}

/// `<p:sldId>` entries in document order.
pub fn slide_id_entries(presentation: &str) -> Vec<SlideIdEntry> {
    let Ok(document) = Document::parse(presentation) else {
        return Vec::new();
    };
    let Some(root) = document.root() else {
        return Vec::new();
    };
    let Some(root_index) = root.position_in(&document) else {
        return Vec::new();
    };
    let Some((list_index, _)) = find_descendant(&document, root_index, "sldIdLst", PRESENTATION_NS)
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_, element) in document.children(list_index) {
        if !element_matches(element, "sldId", PRESENTATION_NS) {
            continue;
        }
        let Some(id) = attr_unprefixed(element, "id")
            .and_then(|value| value.trim().parse::<u32>().ok())
        else {
            continue;
        };
        let Some(rid) = attr_in_ns(element, "id", OFFICE_REL_NS) else {
            continue;
        };
        out.push(SlideIdEntry {
            id,
            rid: rid.trim().to_string(),
            tag: raw_element(presentation, element),
        });
    }
    out
}

/// The next free `p:sldId` id (always at least 256, as PowerPoint requires).
pub fn next_slide_id(presentation: &str) -> u32 {
    let highest = slide_id_entries(presentation)
        .iter()
        .map(|entry| entry.id)
        .max()
        .unwrap_or(FIRST_SLIDE_ID - 1);
    highest.saturating_add(1).max(FIRST_SLIDE_ID)
}

/// Replaces the whole `p:sldIdLst` element with the given raw tags.
pub fn replace_slide_ids(presentation: &str, tags: &[String]) -> Result<String, String> {
    let body = tags.join("");
    let document = Document::parse(presentation)
        .map_err(|error| format!("presentation.xml is not valid XML: {error}"))?;
    let root = document
        .root()
        .ok_or_else(|| "presentation.xml has no root element".to_string())?;
    let root_index = document
        .elements
        .iter()
        .position(|candidate| std::ptr::eq(candidate, root))
        .ok_or_else(|| "presentation root is outside its document".to_string())?;
    if let Some((list_index, list)) = find_child(&document, root_index, "sldIdLst", PRESENTATION_NS) {
        if list.self_closing {
            let open = &presentation[list.start..list.open_end];
            let open = if let Some(stripped) = open.strip_suffix("/>") {
                format!("{stripped}>")
            } else {
                open.to_string()
            };
            let close = format!("</{}>", list.qname);
            return Ok(format!(
                "{}{body}{close}{}",
                &presentation[..list.start],
                &presentation[list.open_end..]
            ));
        }
        let close_start = list.close_start.unwrap_or(list.end);
        let _ = list_index;
        return Ok(format!(
            "{}{body}{}",
            &presentation[..list.open_end],
            &presentation[close_start..]
        ));
    }
    let prefix = if root.prefix.is_empty() {
        String::new()
    } else {
        format!("{}:", root.prefix)
    };
    let rebuilt = format!("<{prefix}sldIdLst>{body}</{prefix}sldIdLst>");
    let anchor = document
        .descendants(root_index)
        .into_iter()
        .find(|(_, element)| {
            element_matches(element, "sldSz", PRESENTATION_NS)
        })
        .map(|(_, element)| element.start)
        .unwrap_or_else(|| root.close_start.unwrap_or(root.end));
    let mut out = String::with_capacity(presentation.len() + rebuilt.len());
    out.push_str(&presentation[..anchor]);
    out.push_str(&rebuilt);
    out.push_str(&presentation[anchor..]);
    Ok(out)
}

/// Every relationship of `ppt/_rels/presentation.xml.rels`.
pub fn relationships(rels: &str) -> Vec<Relationship> {
    let Ok(document) = Document::parse(rels) else {
        return relationships_legacy(rels);
    };
    let Some(root) = document.root() else {
        return Vec::new();
    };
    let root_index = document
        .elements
        .iter()
        .position(|candidate| std::ptr::eq(candidate, root));
    let Some(root_index) = root_index else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (_, element) in document.children(root_index) {
        if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
            continue;
        }
        let id = attr_unprefixed(element, "Id")
            .or_else(|| attr_any_local(element, "Id"))
            .unwrap_or_default()
            .to_string();
        let target = attr_unprefixed(element, "Target")
            .or_else(|| attr_any_local(element, "Target"))
            .unwrap_or_default()
            .to_string();
        let kind = attr_unprefixed(element, "Type")
            .or_else(|| attr_any_local(element, "Type"))
            .unwrap_or_default();
        out.push(Relationship {
            id,
            target,
            is_slide: relation_kind(kind) == "slide",
            tag: raw_element(rels, element),
        });
    }
    out
}

fn relationships_legacy(rels: &str) -> Vec<Relationship> {
    let mut out = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(rels, cursor, "<Relationship") {
        let Some(end) = rels[start..].find('>').map(|offset| start + offset + 1) else {
            break;
        };
        let tag = &rels[start..end];
        cursor = end;
        let id = attribute_text(tag, "Id").unwrap_or_default();
        let target = attribute_text(tag, "Target").unwrap_or_default();
        let kind = attribute_text(tag, "Type").unwrap_or_default();
        out.push(Relationship {
            id,
            target,
            is_slide: relation_kind(&kind) == "slide",
            tag: tag.to_string(),
        });
    }
    out
}

fn relation_kind(kind: &str) -> &str {
    kind.trim_end_matches('/').rsplit('/').next().unwrap_or(kind)
}

/// The next free `rIdN` in a relationship part.
pub fn next_relationship_id(rels: &str) -> String {
    let highest = relationships(rels)
        .iter()
        .filter_map(|relationship| relationship.id.strip_prefix("rId"))
        .filter_map(|number| number.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    format!("rId{}", highest.saturating_add(1))
}

/// Rebuilds the relationship part: `keep` are raw tags kept in place, `added`
/// are `(id, target)` pairs for the slide parts that were just created.
pub fn rebuild_relationships(rels: &str, keep: &[&str], added: &[(String, String)]) -> String {
    match Document::parse(rels) {
        Ok(document) => {
            let Some(root) = document.root() else {
                return rebuild_relationships_legacy(rels, keep, added);
            };
            let prefix = if root.prefix.is_empty() {
                String::new()
            } else {
                format!("{}:", root.prefix)
            };
            let mut body = String::with_capacity(rels.len() + added.len() * 160);
            for tag in keep {
                body.push_str(tag);
            }
            for (id, target) in added {
                body.push_str(&format!(
                    "<{prefix}Relationship Id=\"{}\" Type=\"{SLIDE_REL}\" Target=\"{}\"/>",
                    escape_attr(id),
                    escape_attr(target)
                ));
            }
            if root.self_closing {
                let open = rels[root.start..root.open_end]
                    .strip_suffix("/>")
                    .map(|head| format!("{head}>"))
                    .unwrap_or_else(|| rels[root.start..root.open_end].to_string());
                return format!(
                    "{}{open}{body}</{}>{}",
                    &rels[..root.start],
                    root.qname,
                    &rels[root.open_end..]
                );
            }
            let close_start = root.close_start.unwrap_or(root.end);
            format!(
                "{}{body}{}",
                &rels[..root.open_end],
                &rels[close_start..]
            )
        }
        Err(_) => rebuild_relationships_legacy(rels, keep, added),
    }
}

fn rebuild_relationships_legacy(
    rels: &str,
    keep: &[&str],
    added: &[(String, String)],
) -> String {
    let mut out = String::with_capacity(rels.len() + added.len() * 160);
    out.push_str(&format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{RELS_NS}\">"
    ));
    for tag in keep {
        out.push_str(tag);
    }
    for (id, target) in added {
        out.push_str(&format!(
            "<Relationship Id=\"{}\" Type=\"{SLIDE_REL}\" Target=\"{}\"/>",
            escape_attr(id),
            escape_attr(target)
        ));
    }
    out.push_str("</Relationships>");
    out
}

/// Removes custom-show entries that reference a deleted slide relationship.
/// A custom show that loses every slide is removed as well.
pub fn prune_custom_shows(
    presentation: &str,
    removed_rids: &HashSet<String>,
) -> Result<String, String> {
    if removed_rids.is_empty() {
        return Ok(presentation.to_string());
    }
    let document = Document::parse(presentation)
        .map_err(|error| format!("presentation.xml is not valid XML: {error}"))?;
    let mut removals: Vec<(usize, usize)> = Vec::new();
    for (index, element) in document.elements.iter().enumerate() {
        if !element_matches(element, "custShow", PRESENTATION_NS) {
            continue;
        }
        let mut any_kept = false;
        let mut had_slide = false;
        let mut slide_removals: Vec<(usize, usize)> = Vec::new();
        for (_, child) in document.descendants(index) {
            if !element_matches(child, "sld", PRESENTATION_NS) {
                continue;
            }
            let Some(rid) = attr_in_ns(child, "id", OFFICE_REL_NS) else {
                continue;
            };
            had_slide = true;
            if removed_rids.contains(rid.trim()) {
                slide_removals.push((child.start, child.end));
            } else {
                any_kept = true;
            }
        }
        if !had_slide {
            continue;
        }
        if any_kept {
            removals.extend(slide_removals);
        } else {
            removals.push((element.start, element.end));
        }
    }
    removals.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let mut out = presentation.to_string();
    let mut last_start = usize::MAX;
    for (start, end) in removals {
        if start == last_start {
            continue;
        }
        if start <= end && end <= out.len() {
            out.replace_range(start..end, "");
            last_start = start;
        }
    }
    // A custom-show list whose shows were all removed is itself removed so the
    // presentation manifest stays schema-valid and PowerPoint opens cleanly.
    loop {
        let Ok(document) = Document::parse(&out) else {
            break;
        };
        let mut ranges = Vec::new();
        for (index, element) in document.elements.iter().enumerate() {
            if !element_matches(element, "custShowLst", PRESENTATION_NS) {
                continue;
            }
            let has_show = document
                .descendants(index)
                .into_iter()
                .any(|(_, child)| element_matches(child, "custShow", PRESENTATION_NS));
            if !has_show {
                ranges.push((element.start, element.end));
            }
        }
        if ranges.is_empty() {
            break;
        }
        ranges.sort_by(|a, b| b.0.cmp(&a.0));
        for (start, end) in ranges {
            if start <= end && end <= out.len() {
                out.replace_range(start..end, "");
            }
        }
    }
    Ok(out)
}

/// Adds a `<Override>` for one part, keeping every other byte of the part list.
pub fn add_content_type(content_types: &str, part_name: &str, content_type: &str) -> String {
    let entry = format!(
        "<Override PartName=\"/{}\" ContentType=\"{}\"/>",
        part_name.trim_start_matches('/'),
        content_type
    );
    match content_types.find("</Types>") {
        Some(position) => {
            let mut out = String::with_capacity(content_types.len() + entry.len());
            out.push_str(&content_types[..position]);
            out.push_str(&entry);
            out.push_str(&content_types[position..]);
            out
        }
        None => format!("{content_types}{entry}"),
    }
}

/// Drops the `<Override>` of one part, leaving every other override verbatim.
pub fn remove_content_type(content_types: &str, part_name: &str) -> String {
    let wanted = format!("/{}", part_name.trim_start_matches('/'));
    let mut removals: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0;
    while let Some(start) = find_open(content_types, cursor, "<Override") {
        let Some(end) = content_types[start..].find('>').map(|offset| start + offset + 1) else {
            break;
        };
        let tag = &content_types[start..end];
        cursor = end;
        if attribute_text(tag, "PartName").as_deref() == Some(wanted.as_str()) {
            removals.push((start, end));
        }
    }
    let mut out = content_types.to_string();
    for (start, end) in removals.into_iter().rev() {
        out.replace_range(start..end, "");
    }
    out
}

/// The layout relationship of a slide part, kept verbatim for a new slide so it
/// is placed on the same layout as its neighbour.
pub fn layout_target(slide_rels: &str) -> Option<String> {
    let Ok(document) = Document::parse(slide_rels) else {
        return None;
    };
    document.elements.iter().find_map(|element| {
        if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
            return None;
        }
        let kind = attr_unprefixed(element, "Type").or_else(|| attr_any_local(element, "Type"))?;
        if relation_kind(kind) != "slideLayout" {
            return None;
        }
        attr_unprefixed(element, "Target")
            .or_else(|| attr_any_local(element, "Target"))
            .map(str::to_string)
    })
}

/// A minimal relationship part for a new slide: the layout it follows.
pub fn slide_rels_xml(layout: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{LAYOUT_REL}\" Target=\"{}\"/></Relationships>",
        escape_attr(layout)
    )
}

fn raw_element(xml: &str, element: &Element) -> String {
    xml.get(element.start..element.end)
        .unwrap_or("")
        .to_string()
}

fn find_child<'a>(
    document: &'a Document,
    parent: usize,
    local: &str,
    ns: &str,
) -> Option<(usize, &'a Element)> {
    document
        .children(parent)
        .find(|(_, element)| element_matches(element, local, ns))
}

fn find_descendant<'a>(
    document: &'a Document,
    root: usize,
    local: &str,
    ns: &str,
) -> Option<(usize, &'a Element)> {
    document.descendants(root).into_iter().find(|(_, element)| {
        element_matches(element, local, ns)
    })
}

trait PositionIn {
    fn position_in(self, document: &Document) -> Option<usize>;
}

impl PositionIn for &Element {
    fn position_in(self, document: &Document) -> Option<usize> {
        document
            .elements
            .iter()
            .position(|candidate| std::ptr::eq(candidate, self))
    }
}
