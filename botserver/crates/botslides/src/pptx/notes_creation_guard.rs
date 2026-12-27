//! Validation and relationship completion for created speaker-notes pages.
//!
//! A created notes page must point at a real notes master, link back to its
//! owning slide, avoid every notes target already referenced by another slide,
//! and carry valid placeholder identity. These helpers fail closed before the
//! package is rewritten.

use std::collections::HashSet;

use crate::ooxml::notes;
use crate::ooxml::package::read_part_text;
use crate::ooxml::scan::{group_nesting_unresolved, shape_identity_issue};
use crate::ooxml::xml::{
    attr_any_local, attr_unprefixed, element_matches, resolve_part_target, Document,
    PACKAGE_REL_NS,
};

use super::notes_create::add_relationship;
use super::surgery_parts::{add_content_type, next_relationship_id};

const PRESENTATION: &str = "ppt/presentation.xml";
const PRESENTATION_RELS: &str = "ppt/_rels/presentation.xml.rels";
const NOTES_MASTER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
const NOTES_MASTER_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster";

pub(super) fn ensure_master_content_type(types: String, master: &str) -> String {
    let marker = format!("PartName=\"/{}\"", master.trim_start_matches('/'));
    if types.contains(&marker) {
        return types;
    }
    add_content_type(&types, master, NOTES_MASTER_CONTENT_TYPE)
}

pub(super) fn complete_master_link(
    original: &[u8],
    master: &str,
) -> Result<Option<(String, String)>, String> {
    let Some(rels) = read_part_text(original, PRESENTATION_RELS)? else {
        return Err("the package has no presentation relationship part".to_string());
    };
    if relationship_target(&rels, "/notesMaster").is_some() {
        return Ok(None);
    }
    let Some(presentation) = read_part_text(original, PRESENTATION)? else {
        return Err("the package has no ppt/presentation.xml".to_string());
    };
    let rid = next_relationship_id(&rels);
    let target = master.trim_start_matches("ppt/").to_string();
    let rels = add_relationship(&rels, NOTES_MASTER_REL, &target);
    let presentation = add_notes_master_id(&presentation, &rid);
    Ok(Some((presentation, rels)))
}

fn add_notes_master_id(presentation: &str, rid: &str) -> String {
    if presentation.contains("notesMasterIdLst") {
        return presentation.to_string();
    }
    let prefix = Document::parse(presentation)
        .ok()
        .and_then(|document| {
            document.root().map(|root| {
                if root.prefix.is_empty() {
                    String::new()
                } else {
                    format!("{}:", root.prefix)
                }
            })
        })
        .unwrap_or_else(|| "p:".to_string());
    let block = format!(
        "<{prefix}notesMasterIdLst><{prefix}notesMasterId r:id=\"{rid}\"/></{prefix}notesMasterIdLst>"
    );
    let master_close = format!("</{prefix}sldMasterIdLst>");
    if let Some(at) = presentation.find(&master_close) {
        let split = at + master_close.len();
        return format!("{}{}{}", &presentation[..split], block, &presentation[split..]);
    }
    let slide_list = format!("<{prefix}sldIdLst");
    if let Some(at) = presentation.find(&slide_list) {
        return format!("{}{}{}", &presentation[..at], block, &presentation[at..]);
    }
    let close = format!("</{prefix}presentation>");
    match presentation.rfind(&close) {
        Some(at) => format!("{}{}{}", &presentation[..at], block, &presentation[at..]),
        None => presentation.to_string(),
    }
}

fn relationship_target(rels: &str, suffix: &str) -> Option<String> {
    let document = Document::parse(rels).ok()?;
    for element in &document.elements {
        if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
            continue;
        }
        let kind = attr_unprefixed(element, "Type")
            .or_else(|| attr_any_local(element, "Type"))
            .unwrap_or_default();
        if !kind.ends_with(suffix) {
            continue;
        }
        if let Some(target) = attr_unprefixed(element, "Target")
            .or_else(|| attr_any_local(element, "Target"))
        {
            return Some(target.to_string());
        }
    }
    None
}

pub(super) fn referenced_notes_parts(
    original: &[u8],
    existing: &HashSet<String>,
) -> Result<HashSet<String>, String> {
    let mut out = HashSet::new();
    for name in existing {
        if !(name.starts_with("ppt/slides/_rels/") && name.ends_with(".rels")) {
            continue;
        }
        let Some(slide_part) = slide_part_from_rels(name) else {
            continue;
        };
        let Some(rels) = read_part_text(original, name)? else {
            continue;
        };
        let Ok(document) = Document::parse(&rels) else {
            continue;
        };
        for element in &document.elements {
            if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
                continue;
            }
            let Some(target) = attr_unprefixed(element, "Target")
                .or_else(|| attr_any_local(element, "Target"))
            else {
                continue;
            };
            let resolved = resolve_part_target(&slide_part, target);
            if resolved.contains("notesSlides/") {
                out.insert(resolved);
            }
        }
    }
    Ok(out)
}

fn slide_part_from_rels(rels: &str) -> Option<String> {
    let (dir, base) = rels.rsplit_once("/_rels/")?;
    let base = base.strip_suffix(".rels")?;
    Some(format!("{dir}/{base}"))
}

pub(super) fn validate_created_notes(
    part: &str,
    xml: &str,
    lines: &[String],
) -> Result<(), String> {
    let document = Document::parse(xml)
        .map_err(|error| format!("created notes page {part} is invalid XML: {error}"))?;
    if document.root().map(|root| root.local.as_str()) != Some("notes") {
        return Err(format!("created notes page {part} has no p:notes root"));
    }
    let parsed = notes::parse_notes(part, xml);
    if let Some(reason) = parsed.invalid {
        return Err(format!("created notes page {part} is invalid: {reason}"));
    }
    let expected: Vec<String> = lines
        .iter()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .collect();
    if parsed.paragraphs != expected {
        return Err(format!(
            "created notes page {part} text does not match the model"
        ));
    }
    let Some((_, shape)) = parsed.body.first() else {
        return Err(format!("created notes page {part} has no notes body"));
    };
    if shape.placeholder.as_deref() != Some("body") {
        return Err(format!(
            "created notes page {part} body placeholder is not type=body"
        ));
    }
    if shape_identity_issue(xml).is_some() || group_nesting_unresolved(xml) {
        return Err(format!(
            "created notes page {part} has ambiguous shape or group identity"
        ));
    }
    Ok(())
}

pub(super) fn validate_created_notes_rels(
    part: &str,
    rels: &str,
    master: &str,
    slide_part: &str,
) -> Result<(), String> {
    let document = Document::parse(rels)
        .map_err(|error| format!("created notes relationships for {part} are invalid: {error}"))?;
    let mut master_linked = false;
    let mut slide_linked = false;
    for element in &document.elements {
        if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
            continue;
        }
        let external = attr_unprefixed(element, "TargetMode")
            .or_else(|| attr_any_local(element, "TargetMode"))
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
        if external {
            continue;
        }
        let kind = attr_unprefixed(element, "Type")
            .or_else(|| attr_any_local(element, "Type"))
            .unwrap_or("");
        let Some(target) = attr_unprefixed(element, "Target")
            .or_else(|| attr_any_local(element, "Target"))
        else {
            continue;
        };
        let resolved = resolve_part_target(part, target);
        let kind_name = kind.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        if kind_name == "notesMaster" && resolved == master {
            master_linked = true;
        }
        if resolved == slide_part {
            slide_linked = true;
        }
    }
    if !slide_linked || !notes::notes_backlink(rels, part, slide_part) {
        return Err(format!(
            "created notes relationships for {part} lack a slide backlink to {slide_part}"
        ));
    }
    if !master_linked {
        return Err(format!(
            "created notes relationships for {part} lack the notes master {master}"
        ));
    }
    Ok(())
}
