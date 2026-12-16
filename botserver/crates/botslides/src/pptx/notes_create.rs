//! Creating a speaker-notes page (#3268).
//!
//! Patching an existing notes page is [`super::super::ooxml::notes`]: it rewrites
//! the `<a:p>` elements of the body placeholder. A slide that has **no** notes
//! page cannot be patched, and refusing the save made the caller rebuild the
//! whole deck for one line of speaker text. This module writes the missing part
//! instead: a fresh `ppt/notesSlides/notesSlideN.xml`, its relationship part
//! (`notesMaster` + `slide`), the slide's relationship to it and its content-type
//! override. Every other part keeps its bytes.
//!
//! PowerPoint only accepts a notes page in a deck that ships a notes master, so
//! [`notes_master`] answers whether the package has one; a package without it
//! stays a typed refusal rather than a deck that opens with repair prompts.

use std::collections::HashSet;

use crate::ooxml::package::{
    part_names, read_part_text, rewrite_package_editing, PackageEdits,
};
use crate::ooxml::scan::escape_xml;

use super::surgery_parts::{add_content_type, next_relationship_id};

const CONTENT_TYPES: &str = "[Content_Types].xml";
const PRESENTATION_RELS: &str = "ppt/_rels/presentation.xml.rels";
const NOTES_SLIDE_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
const NOTES_SLIDE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
const NOTES_MASTER_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster";
const SLIDE_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
/// The notes body placeholder, in the coordinates PowerPoint writes for a 4:3
/// notes page. Only the text matters to this path; the geometry is what the
/// notes master expects.
const NOTES_BODY: &str = "<a:off x=\"685800\" y=\"4343400\"/><a:ext cx=\"5486400\" cy=\"4114800\"/>";

/// One notes page the save has to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNotes {
    /// The slide part the page belongs to.
    pub slide_part: String,
    /// The speaker text, one entry per note paragraph.
    pub lines: Vec<String>,
}

/// The notes master of the package, as a package name (`ppt/notesMasters/…`).
pub fn notes_master(original: &[u8]) -> Result<Option<String>, String> {
    if let Some(rels) = read_part_text(original, PRESENTATION_RELS)? {
        if let Some(target) = relationship_target(&rels, "/notesMaster") {
            return Ok(Some(package_name(&target)));
        }
    }
    let mut names = part_names(original)?;
    names.sort();
    Ok(names
        .into_iter()
        .find(|name| name.starts_with("ppt/notesMasters/") && name.ends_with(".xml")))
}

/// Writes every missing notes page, then the package once.
pub fn apply_notes_creations(
    original: &[u8],
    creations: &[NewNotes],
) -> Result<Vec<u8>, String> {
    if creations.is_empty() {
        return Ok(original.to_vec());
    }
    let Some(master) = notes_master(original)? else {
        return Err("the package has no notes master".to_string());
    };
    let Some(content_types) = read_part_text(original, CONTENT_TYPES)? else {
        return Err("the package has no [Content_Types].xml".to_string());
    };
    let existing: HashSet<String> = part_names(original)?.into_iter().collect();
    let mut types = content_types;
    let mut edits = PackageEdits::new();
    let mut number = existing
        .iter()
        .filter_map(|name| {
            name.strip_prefix("ppt/notesSlides/notesSlide")?
                .strip_suffix(".xml")?
                .parse::<usize>()
                .ok()
        })
        .max()
        .unwrap_or(0)
        .saturating_add(1);
    let mut written: HashSet<String> = existing;

    for creation in creations {
        let part = loop {
            let candidate = format!("ppt/notesSlides/notesSlide{number}.xml");
            number = number.saturating_add(1);
            if !written.contains(&candidate) {
                break candidate;
            }
        };
        written.insert(part.clone());
        edits.add(&part, notes_page_xml(&creation.lines).into_bytes());
        edits.add(
            &rels_part_name(&part),
            notes_rels_xml(&master, &creation.slide_part).into_bytes(),
        );
        let slide_rels = rels_part_name(&creation.slide_part);
        let (current, existed) = match read_part_text(original, &slide_rels)? {
            Some(rels) => (rels, true),
            None => (
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><Relationships xmlns=\"{RELS_NS}\"></Relationships>"
                ),
                false,
            ),
        };
        let target = format!("../notesSlides/{}", base_of(&part));
        let updated = add_relationship(&current, NOTES_SLIDE_REL, &target).into_bytes();
        if existed {
            edits.put(&slide_rels, updated);
        } else {
            // The slide had no relationship part at all (`put` only replaces an
            // entry that exists).
            edits.add(&slide_rels, updated);
        }
        types = add_content_type(&types, &part, NOTES_SLIDE_CONTENT_TYPE);
    }
    edits.put(CONTENT_TYPES, types.into_bytes());
    rewrite_package_editing(original, &edits)
}

/// The notes page, as PowerPoint writes it: a `spTree` whose body placeholder
/// carries the speaker text. Generated placeholders (slide image, number,
/// footer) are optional and only come from the notes master.
pub fn notes_page_xml(lines: &[String]) -> String {
    let paragraphs: String = if lines.is_empty() {
        empty_paragraph()
    } else {
        lines
            .iter()
            .map(|line| paragraph(line))
            .collect::<String>()
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <p:notes xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
         xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">\
         <p:cSld><p:spTree>\
         <p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>\
         <p:grpSpPr/>\
         <p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notes Placeholder 1\"/>\
         <p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr>\
         <p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr>\
         <p:spPr><a:xfrm>{NOTES_BODY}</a:xfrm></p:spPr>\
         <p:txBody><a:bodyPr/><a:lstStyle/>{paragraphs}</p:txBody></p:sp>\
         </p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"
    )
}

/// The relationship part of a notes page: its master and the slide it belongs
/// to, which is what makes PowerPoint show it on that slide.
pub fn notes_rels_xml(master: &str, slide_part: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{NOTES_MASTER_REL}\" Target=\"../{}\"/>\
         <Relationship Id=\"rId2\" Type=\"{SLIDE_REL}\" Target=\"../slides/{}\"/>\
         </Relationships>",
        master.trim_start_matches("ppt/"),
        base_of(slide_part)
    )
}

fn paragraph(line: &str) -> String {
    if line.trim().is_empty() {
        return empty_paragraph();
    }
    format!("<a:p><a:r><a:t>{}</a:t></a:r></a:p>", escape_xml(line))
}

fn empty_paragraph() -> String {
    "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".to_string()
}

/// Adds one `<Relationship>` before the closing tag, keeping every other byte.
pub fn add_relationship(rels: &str, kind: &str, target: &str) -> String {
    let id = next_relationship_id(rels);
    let tag = if let Ok(document) = crate::ooxml::xml::Document::parse(rels) {
        if let Some(root) = document.root() {
            let prefix = if root.prefix.is_empty() {
                String::new()
            } else {
                format!("{}:", root.prefix)
            };
            format!(
                "<{prefix}Relationship Id=\"{id}\" Type=\"{}\" Target=\"{}\"/>",
                crate::ooxml::xml::escape_attr(kind),
                crate::ooxml::xml::escape_attr(target)
            )
        } else {
            format!(
                "<Relationship Id=\"{id}\" Type=\"{}\" Target=\"{}\"/>",
                crate::ooxml::xml::escape_attr(kind),
                crate::ooxml::xml::escape_attr(target)
            )
        }
    } else {
        format!(
            "<Relationship Id=\"{id}\" Type=\"{}\" Target=\"{}\"/>",
            crate::ooxml::xml::escape_attr(kind),
            crate::ooxml::xml::escape_attr(target)
        )
    };
    match rels.rfind("</") {
        Some(position) if rels[position..].contains('>') => {
            format!("{}{}{}", &rels[..position], tag, &rels[position..])
        }
        _ => format!("{rels}{tag}"),
    }
}

/// The `Target` of the first relationship whose `Type` ends with `suffix`.
fn relationship_target(rels: &str, suffix: &str) -> Option<String> {
    let document = crate::ooxml::xml::Document::parse(rels).ok()?;
    for element in &document.elements {
        if !crate::ooxml::xml::element_matches(
            element,
            "Relationship",
            crate::ooxml::xml::PACKAGE_REL_NS,
        ) {
            continue;
        }
        let kind = crate::ooxml::xml::attr_unprefixed(element, "Type")
            .or_else(|| crate::ooxml::xml::attr_any_local(element, "Type"))
            .unwrap_or_default();
        if !kind.ends_with(suffix) {
            continue;
        }
        if let Some(target) = crate::ooxml::xml::attr_unprefixed(element, "Target")
            .or_else(|| crate::ooxml::xml::attr_any_local(element, "Target"))
        {
            return Some(target.to_string());
        }
    }
    None
}

/// `notesMasters/notesMaster1.xml` (relative to `ppt/`) → the package name.
fn package_name(target: &str) -> String {
    let target = target.trim_start_matches('/');
    if target.starts_with("ppt/") {
        target.to_string()
    } else {
        format!("ppt/{target}")
    }
}

/// `ppt/notesSlides/notesSlide3.xml` → `ppt/notesSlides/_rels/notesSlide3.xml.rels`.
fn rels_part_name(part: &str) -> String {
    let base = base_of(part);
    match part.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/_rels/{base}.rels"),
        None => format!("_rels/{base}.rels"),
    }
}

fn base_of(part: &str) -> &str {
    part.rsplit('/').next().unwrap_or(part)
}
