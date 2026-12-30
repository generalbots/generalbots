//! Synthesizing a minimal notes master for decks that never shipped one (#4186).
//!
//! A deck exported from PowerPoint without speaker notes has no
//! `ppt/notesMasters/notesMaster1.xml`. Creating a notes page for such a deck
//! must bring the whole notes graph with it: the master part, its theme
//! relationship, the presentation relationship + `p:notesMasterIdLst` entry,
//! the content-type overrides and — only when the package has no theme at all —
//! a minimal theme part. Existing themes, presentation relationships and every
//! unrelated part keep their bytes.
//!
//! A package that *references* a notes master that is missing or malformed is a
//! different case: repairing it would guess what the author's master meant, so
//! [`package_claims_notes_master`] reports it and the caller keeps the typed
//! refusal.

use std::collections::HashSet;

use crate::ooxml::package::read_part_text;
use crate::ooxml::xml::{
    attr_any_local, attr_unprefixed, element_matches, escape_attr, Document, PACKAGE_REL_NS,
};

const CONTENT_TYPES: &str = "[Content_Types].xml";
const PRESENTATION: &str = "ppt/presentation.xml";
const PRESENTATION_RELS: &str = "ppt/_rels/presentation.xml.rels";
const RELS_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
pub(super) const NOTES_MASTER_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml";
pub(super) const THEME_REL: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme";
pub(super) const THEME_CONTENT_TYPE: &str =
    "application/vnd.openxmlformats-officedocument.theme+xml";

/// The package parts a caller must write to create a missing notes master.
pub(super) struct SynthesizedMaster {
    /// Package name of the notes master (`ppt/notesMasters/notesMaster1.xml`).
    pub master_part: String,
    pub master_xml: String,
    /// Relationship part of the notes master.
    pub master_rels_part: String,
    pub master_rels_xml: String,
    /// Theme the notes master links to.
    pub theme_part: String,
    /// Set only when the package had no theme part at all.
    pub new_theme_xml: Option<String>,
    /// Relative target to add to the presentation relationship part when the
    /// deck did not have a presentation → theme relationship yet.
    pub presentation_theme_target: Option<String>,
}

/// True when the package already references/contains a notes master that
/// [`super::notes_create::notes_master`] could not validate. Such a package is
/// refused instead of being repaired by synthesis.
pub(super) fn package_claims_notes_master(
    original: &[u8],
    names: &HashSet<String>,
) -> Result<bool, String> {
    if names.iter().any(|name| name.starts_with("ppt/notesMasters/")) {
        return Ok(true);
    }
    if let Some(rels) = read_part_text(original, PRESENTATION_RELS)? {
        if has_relationship_kind(&rels, "/notesMaster") {
            return Ok(true);
        }
    }
    if let Some(types) = read_part_text(original, CONTENT_TYPES)? {
        if types.contains("/ppt/notesMasters/") || types.contains("notesMaster+xml") {
            return Ok(true);
        }
    }
    if let Some(presentation) = read_part_text(original, PRESENTATION)? {
        if presentation.contains("notesMasterIdLst") {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Plans the minimal notes master graph for a package that has none.
pub(super) fn synthesize_notes_master(
    original: &[u8],
    names: &HashSet<String>,
) -> Result<SynthesizedMaster, String> {
    let rels = read_part_text(original, PRESENTATION_RELS)?
        .ok_or_else(|| "the package has no presentation relationship part".to_string())?;
    let linked_theme = relationship_part(&rels, "/theme", "ppt/presentation.xml", names);
    let (theme_part, new_theme_xml, presentation_theme_target) = match linked_theme {
        Some(theme) => (theme, None, None),
        None => {
            let existing = names
                .iter()
                .filter(|name| name.starts_with("ppt/theme/") && name.ends_with(".xml"))
                .min()
                .cloned();
            match existing {
                Some(theme) => {
                    let target = presentation_target(&theme);
                    (theme, None, Some(target))
                }
                None => {
                    let theme = next_numbered_part(names, "ppt/theme/theme", ".xml");
                    let target = presentation_target(&theme);
                    (theme, Some(super::static_parts::theme_xml()), Some(target))
                }
            }
        }
    };

    let master_part = next_numbered_part(names, "ppt/notesMasters/notesMaster", ".xml");
    let master_rels_part = rels_part_name(&master_part);
    let master_xml = super::notes_export::notes_master_xml();
    let document = Document::parse(&master_xml)
        .map_err(|error| format!("synthesized notes master is not valid XML: {error}"))?;
    if document.root().map(|root| root.local.as_str()) != Some("notesMaster") {
        return Err("synthesized notes master is not a p:notesMaster".to_string());
    }
    let theme_rel_target = master_theme_target(&theme_part);
    let master_rels_xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\
         <Relationships xmlns=\"{RELS_NS}\">\
         <Relationship Id=\"rId1\" Type=\"{THEME_REL}\" Target=\"{}\"/>\
         </Relationships>",
        escape_attr(&theme_rel_target)
    );
    Document::parse(&master_rels_xml)
        .map_err(|error| format!("synthesized notes master relationships are invalid: {error}"))?;

    Ok(SynthesizedMaster {
        master_part,
        master_xml,
        master_rels_part,
        master_rels_xml,
        theme_part,
        new_theme_xml,
        presentation_theme_target,
    })
}

fn has_relationship_kind(rels: &str, suffix: &str) -> bool {
    let Ok(document) = Document::parse(rels) else {
        return false;
    };
    document.elements.iter().any(|element| {
        if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
            return false;
        }
        relationship_type(element).is_some_and(|kind| kind.ends_with(suffix))
    })
}

fn relationship_part(
    rels: &str,
    suffix: &str,
    base: &str,
    names: &HashSet<String>,
) -> Option<String> {
    let document = Document::parse(rels).ok()?;
    for element in &document.elements {
        if !element_matches(element, "Relationship", PACKAGE_REL_NS) {
            continue;
        }
        if is_external(element) {
            continue;
        }
        let Some(kind) = relationship_type(element) else {
            continue;
        };
        if !kind.ends_with(suffix) {
            continue;
        }
        let Some(target) = attr_unprefixed(element, "Target")
            .or_else(|| attr_any_local(element, "Target"))
        else {
            continue;
        };
        let resolved = crate::ooxml::xml::resolve_part_target(base, target);
        if names.contains(&resolved) {
            return Some(resolved);
        }
    }
    None
}

fn relationship_type(element: &crate::ooxml::xml::Element) -> Option<&str> {
    attr_unprefixed(element, "Type").or_else(|| attr_any_local(element, "Type"))
}

fn is_external(element: &crate::ooxml::xml::Element) -> bool {
    attr_unprefixed(element, "TargetMode")
        .or_else(|| attr_any_local(element, "TargetMode"))
        .is_some_and(|mode| mode.eq_ignore_ascii_case("External"))
}

fn next_numbered_part(names: &HashSet<String>, prefix: &str, suffix: &str) -> String {
    let highest = names
        .iter()
        .filter_map(|name| {
            name.strip_prefix(prefix)?
                .strip_suffix(suffix)?
                .parse::<usize>()
                .ok()
        })
        .max()
        .unwrap_or(0);
    format!("{prefix}{}{suffix}", highest.saturating_add(1))
}

fn presentation_target(part: &str) -> String {
    part.strip_prefix("ppt/").unwrap_or(part).to_string()
}

fn master_theme_target(theme_part: &str) -> String {
    format!("../{}", presentation_target(theme_part))
}

fn rels_part_name(part: &str) -> String {
    let base = part.rsplit('/').next().unwrap_or(part);
    match part.rsplit_once('/') {
        Some((dir, _)) => format!("{dir}/_rels/{base}.rels"),
        None => format!("_rels/{base}.rels"),
    }
}
