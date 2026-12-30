//! Slide part order, as the deck presents it (#2041, #4250).
//!
//! Writing text back into a package must address the same slide the editor
//! model holds. The presentation order (`p:sldIdLst` → relationship → part) is
//! authoritative; a part file name (`slide7.xml`) is only storage. Decks
//! reordered in PowerPoint, or produced by other tools, routinely disagree, so
//! import and the text patch both resolve the order here instead of sorting by
//! the digits in the file name.
//!
//! Resolution is namespace-aware and validates the complete manifest before a
//! sequence is accepted. A legal whitespace/quote/alias variant must yield the
//! exact same IDs and parts; a partial list, duplicate relationship ID, missing
//! target or non-slide target is an error, never a shorter writable deck.
//!
//! The former scanner kept whatever it happened to parse with
//! `names.retain(|name| archive.by_name(name).is_ok())`, so one legal line feed
//! silently shortened the deck. Unresolved entries are now rejected instead.

use std::collections::{HashMap, HashSet};
use std::io::{Cursor, Read, Seek};
use zip::ZipArchive;

use crate::ooxml::xml::{
    attr_in_ns, attr_unprefixed, resolve_part_target, Document, OFFICE_REL_NS, PACKAGE_REL_NS,
    PRESENTATION_NS,
};
use crate::types::PresentationSection;

const SECTION_LIST_NS: &str = "http://schemas.microsoft.com/office/powerpoint/2010/main";

/// One slide of the presentation manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlideRef {
    /// Part name inside the package (`ppt/slides/slideN.xml`).
    pub part: String,
    /// Persistent presentation id (`p:sldId/@id`), when the manifest names one.
    pub presentation_id: Option<String>,
    /// Presentation relationship id (`r:id`) that resolves to the part.
    pub relationship_id: Option<String>,
}

impl SlideRef {
    /// Stable identity persisted in the editor model and matched on save.
    pub fn key(&self) -> String {
        slide_key(self.presentation_id.as_deref(), &self.part)
    }
}

/// Stable slide identity used by import and preserve: persistent presentation
/// id plus the resolved part name. Both survive reorders and hide flags.
pub fn slide_key(presentation_id: Option<&str>, part: &str) -> String {
    match presentation_id {
        Some(id) if !id.trim().is_empty() => format!("pptx:{}:{}", id.trim(), part),
        _ => format!("pptx:part:{}", part),
    }
}

/// Slide parts and persistent IDs in presentation order.
///
/// Falls back to the numeric file-name order only when the presentation
/// manifest itself is absent (no `presentation.xml` or no `p:sldIdLst`), which
/// is what the importer did before; a package with a manifest that cannot be
/// resolved completely is rejected instead of writing the wrong slide.
pub fn slide_order(bytes: &[u8]) -> Result<Vec<SlideRef>, String> {
    Ok(slide_manifest(bytes)?.0)
}

/// Named sections (`p14:sectionLst`) resolved against the presentation order
/// (#4851, #4776). Each section's start is its first slide's index in
/// `slide_order`; `start_key` is that slide's stable identity, so Outline,
/// Delivery and a reopened PPTX all agree on the same boundary. Sections may
/// be non-contiguous in PowerPoint (a slide inserted or moved into another
/// section leaves a gap), so each section keeps its members in presentation
/// order while the global order still comes from `p:sldIdLst`. A section list
/// with unknown, repeated or uncovered slides is still an error.
pub fn slide_sections(bytes: &[u8]) -> Result<Vec<PresentationSection>, String> {
    Ok(slide_manifest(bytes)?.1)
}

fn slide_manifest(
    bytes: &[u8],
) -> Result<(Vec<SlideRef>, Vec<PresentationSection>), String> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("open pptx: {e}"))?;

    if let Some(manifest) = presentation_order(&mut archive)? {
        return Ok(manifest);
    }
    let order = by_file_name(&mut archive)
        .into_iter()
        .map(|part| SlideRef {
            part,
            presentation_id: None,
            relationship_id: None,
        })
        .collect();
    Ok((order, Vec::new()))
}

/// Slide part names (`ppt/slides/slideN.xml`) in presentation order.
#[cfg(test)]
pub fn slide_part_names(bytes: &[u8]) -> Result<Vec<String>, String> {
    Ok(slide_order(bytes)?
        .into_iter()
        .map(|slide| slide.part)
        .collect())
}

fn presentation_order<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<Option<(Vec<SlideRef>, Vec<PresentationSection>)>, String> {
    let Some(presentation) = read_part(archive, "ppt/presentation.xml")? else {
        return Ok(None);
    };
    let document = Document::parse(&presentation)
        .map_err(|error| format!("ppt/presentation.xml: {error}"))?;
    let Some((presentation_id, _presentation_el)) =
        document.root_in_ns("presentation", PRESENTATION_NS)
    else {
        return Err("ppt/presentation.xml has no presentation root".to_string());
    };
    let Some(list_id) = find_slide_list(&document, presentation_id) else {
        return Ok(None);
    };
    let list = document
        .element(list_id)
        .ok_or_else(|| "p:sldIdLst is outside presentation.xml".to_string())?;
    let list_children: Vec<usize> = list.children.clone();
    let mut entry_ids = Vec::new();
    for child_id in list_children {
        let entry = document
            .element(child_id)
            .ok_or_else(|| "p:sldIdLst child is outside presentation.xml".to_string())?;
        if crate::ooxml::xml::element_matches(entry, "sldId", PRESENTATION_NS) {
            entry_ids.push(child_id);
        }
    }
    // A present slide list is authoritative even when empty: slide parts in the
    // ZIP that the list does not name are unreferenced content, never slides.
    if entry_ids.is_empty() {
        return Ok(Some((Vec::new(), Vec::new())));
    }

    let Some(rels) = read_part(archive, "ppt/_rels/presentation.xml.rels")? else {
        return Err(
            "ppt/presentation.xml lists slides but ppt/_rels/presentation.xml.rels is missing"
                .to_string(),
        );
    };
    let rels_doc = Document::parse(&rels).map_err(|error| {
        format!("ppt/_rels/presentation.xml.rels: {error}")
    })?;
    let (rels_root_id, _rels_root) = rels_doc
        .root_in_ns("Relationships", PACKAGE_REL_NS)
        .ok_or_else(|| "ppt/_rels/presentation.xml.rels has no Relationships root".to_string())?;
    let mut relationships: HashMap<String, RelationshipEntry> = HashMap::new();
    for (_, rel) in rels_doc.children(rels_root_id) {
        if !crate::ooxml::xml::element_matches(rel, "Relationship", PACKAGE_REL_NS) {
            continue;
        }
        let id = attr_unprefixed(rel, "Id")
            .or_else(|| crate::ooxml::xml::attr_any_local(rel, "Id"))
            .ok_or_else(|| "a presentation relationship has no Id".to_string())?;
        if relationships.contains_key(id) {
            return Err(format!("duplicate presentation relationship Id {id}"));
        }
        let target = attr_unprefixed(rel, "Target")
            .or_else(|| crate::ooxml::xml::attr_any_local(rel, "Target"))
            .ok_or_else(|| format!("relationship {id} has no Target"))?;
        let kind = attr_unprefixed(rel, "Type")
            .or_else(|| crate::ooxml::xml::attr_any_local(rel, "Type"))
            .ok_or_else(|| format!("relationship {id} has no Type"))?;
        let external = attr_unprefixed(rel, "TargetMode")
            .or_else(|| crate::ooxml::xml::attr_any_local(rel, "TargetMode"))
            .is_some_and(|mode| mode.eq_ignore_ascii_case("External"));
        relationships.insert(
            id.to_string(),
            RelationshipEntry {
                id: id.to_string(),
                target: target.to_string(),
                kind: kind.to_string(),
                external,
            },
        );
    }

    let mut out = Vec::new();
    let mut persistent_ids = HashSet::new();
    let mut target_parts = HashSet::new();
    for child_id in entry_ids {
        let entry = document
            .element(child_id)
            .ok_or_else(|| "p:sldIdLst child is outside presentation.xml".to_string())?;
        let persistent = attr_unprefixed(entry, "id")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| "a p:sldId entry has no persistent id".to_string())?;
        if !persistent_ids.insert(persistent.to_string()) {
            return Err(format!("duplicate persistent slide id {persistent}"));
        }
        let relationship_id = attr_in_ns(entry, "id", OFFICE_REL_NS)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("p:sldId {persistent} has no r:id"))?;
        let rel = relationships.get(relationship_id).ok_or_else(|| {
            format!(
                "p:sldId {persistent} references missing presentation relationship {relationship_id}"
            )
        })?;
        if !relationship_is_slide(&rel.kind) {
            return Err(format!(
                "presentation relationship {relationship_id} has type '{}', not slide",
                rel.kind
            ));
        }
        if rel.external {
            return Err(format!(
                "presentation slide relationship {relationship_id} is external"
            ));
        }
        let part = resolve_part_target("ppt/presentation.xml", &rel.target);
        if !target_parts.insert(part.clone()) {
            return Err(format!(
                "slide part {part} is referenced by more than one p:sldId"
            ));
        }
        if archive.by_name(&part).is_err() {
            return Err(format!(
                "slide relationship {relationship_id} targets missing part {part}"
            ));
        }
        validate_slide_part(archive, &part, relationship_id)?;
        out.push(SlideRef {
            part,
            presentation_id: Some(persistent.to_string()),
            relationship_id: Some(rel.id.clone()),
        });
    }
    let sections = parse_sections(&document, presentation_id, &out)?;
    Ok(Some((out, sections)))
}

fn section_namespace_ok(namespace: Option<&str>) -> bool {
    namespace.is_none() || namespace == Some(SECTION_LIST_NS)
}

fn parse_sections(
    document: &Document,
    presentation_id: usize,
    order: &[SlideRef],
) -> Result<Vec<PresentationSection>, String> {
    let lists: Vec<usize> = document
        .descendants(presentation_id)
        .into_iter()
        .filter(|(_, element)| {
            element.local == "sectionLst" && section_namespace_ok(element.namespace.as_deref())
        })
        .map(|(index, _)| index)
        .collect();
    if lists.len() > 1 {
        return Err("presentation.xml has more than one section list".to_string());
    }
    let Some(&list_id) = lists.first() else {
        return Ok(Vec::new());
    };
    let mut slides_by_id: HashMap<u32, (usize, String)> = HashMap::new();
    for (index, slide) in order.iter().enumerate() {
        let Some(raw) = slide.presentation_id.as_deref() else {
            continue;
        };
        let Ok(id) = raw.trim().parse::<u32>() else {
            continue;
        };
        slides_by_id.entry(id).or_insert((index, slide.key()));
    }
    let mut sections = Vec::new();
    let mut seen_ids = HashSet::new();
    let mut seen_slides = HashSet::new();
    let mut previous_start: Option<usize> = None;
    for (section_index, section) in document.children(list_id) {
        if section.local != "section"
            || !section_namespace_ok(section.namespace.as_deref())
        {
            continue;
        }
        let name = attr_unprefixed(section, "name")
            .or_else(|| crate::ooxml::xml::attr_any_local(section, "name"))
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() {
            return Err("a presentation section has no name".to_string());
        }
        let id = attr_unprefixed(section, "id")
            .or_else(|| crate::ooxml::xml::attr_any_local(section, "id"))
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("section-{}", sections.len() + 1));
        if !seen_ids.insert(id.clone()) {
            return Err(format!("duplicate presentation section id {id}"));
        }
        let mut slide_list_id = None;
        for (child_id, child) in document.children(section_index) {
            if child.local != "sldIdLst"
                || !section_namespace_ok(child.namespace.as_deref())
            {
                continue;
            }
            if slide_list_id.replace(child_id).is_some() {
                return Err(format!("section '{name}' has more than one slide list"));
            }
        }
        let Some(slide_list_id) = slide_list_id else {
            return Err(format!("section '{name}' has no slide list"));
        };
        let mut positions = Vec::new();
        for (_, slide_ref) in document.children(slide_list_id) {
            if slide_ref.local != "sldId"
                || !section_namespace_ok(slide_ref.namespace.as_deref())
            {
                continue;
            }
            let raw_id = attr_unprefixed(slide_ref, "id")
                .or_else(|| crate::ooxml::xml::attr_any_local(slide_ref, "id"))
                .ok_or_else(|| format!("section '{name}' has a slide reference without id"))?;
            let slide_id = raw_id
                .trim()
                .parse::<u32>()
                .map_err(|_| format!("section slide id {raw_id} is not numeric"))?;
            let Some((position, _)) = slides_by_id.get(&slide_id) else {
                return Err(format!(
                    "section '{name}' references unknown slide id {slide_id}"
                ));
            };
            if !seen_slides.insert(*position) {
                return Err(format!("section '{name}' repeats slide id {slide_id}"));
            }
            positions.push(*position);
        }
        if positions.is_empty() {
            continue;
        }
        positions.sort_unstable();
        let first = positions[0];
        // PowerPoint can keep a section list non-contiguous when a later
        // authoring pass inserts or moves a slide into another section (the
        // real PPTX-BOARD-01 fixture has Board [256, 258, 259] and Appendix
        // [257] in presentation order). Keep each section's membership in
        // presentation order while still rejecting duplicate/uncovered lists;
        // slide order itself always comes from p:sldIdLst, never this list.
        if previous_start.is_some_and(|previous| first <= previous) {
            return Err(format!(
                "section '{name}' is out of presentation order"
            ));
        }
        previous_start = Some(first);
        let slide_ids = positions
            .iter()
            .map(|position| order[*position].key())
            .collect();
        sections.push(PresentationSection {
            id,
            name,
            start: first,
            start_key: Some(order[first].key()),
            slide_ids,
        });
    }
    if sections.is_empty() {
        return Ok(Vec::new());
    }
    if seen_slides.len() != order.len() {
        return Err("presentation sections do not cover every slide".to_string());
    }
    Ok(sections)
}

struct RelationshipEntry {
    id: String,
    target: String,
    kind: String,
    external: bool,
}

fn find_slide_list(document: &Document, presentation_id: usize) -> Option<usize> {
    let direct = document
        .children(presentation_id)
        .find(|(_, element)| {
            crate::ooxml::xml::element_matches(element, "sldIdLst", PRESENTATION_NS)
        })
        .map(|(index, _)| index);
    if direct.is_some() {
        return direct;
    }
    // A few producers wrap the slide list in an extension; accept a descendant
    // only when it is the sole list under the presentation element.
    let mut found = None;
    for (index, element) in document.descendants(presentation_id) {
        if !crate::ooxml::xml::element_matches(element, "sldIdLst", PRESENTATION_NS) {
            continue;
        }
        if found.replace(index).is_some() {
            return None;
        }
    }
    found
}

fn relationship_is_slide(kind: &str) -> bool {
    matches!(
        kind.trim(),
        "slide"
            | "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide"
            | "http://purl.oclc.org/ooxml/officeDocument/relationships/slide"
    )
}

fn validate_slide_part<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    part: &str,
    relationship_id: &str,
) -> Result<(), String> {
    let bytes = read_part_bytes(archive, part)?
        .ok_or_else(|| format!("slide relationship {relationship_id} targets missing part {part}"))?;
    let xml = String::from_utf8_lossy(&bytes);
    let document = Document::parse(&xml)
        .map_err(|error| format!("slide part {part} is not readable XML: {error}"))?;
    if document.root_in_ns("sld", PRESENTATION_NS).is_none() {
        return Err(format!(
            "slide relationship {relationship_id} targets {part}, which is not a slide part"
        ));
    }
    Ok(())
}

fn read_part<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<Option<String>, String> {
    let Ok(mut file) = archive.by_name(name) else {
        return Ok(None);
    };
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|error| format!("read {name}: {error}"))?;
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn read_part_bytes<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
) -> Result<Option<Vec<u8>>, String> {
    let Ok(mut file) = archive.by_name(name) else {
        return Ok(None);
    };
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|error| format!("read {name}: {error}"))?;
    Ok(Some(buf))
}

fn by_file_name<R: Read + Seek>(archive: &mut ZipArchive<R>) -> Vec<String> {
    let mut names = Vec::new();
    for index in 0..archive.len() {
        let Ok(file) = archive.by_index(index) else {
            continue;
        };
        let name = match file.name() {
            Ok(name) => name.to_string(),
            Err(error) => {
                log::warn!(
                    "slides order: archive entry {index} has no readable name ({error}); skipping"
                );
                String::new()
            }
        };
        if name.starts_with("ppt/slides/")
            && name.starts_with("ppt/slides/slide")
            && name.ends_with(".xml")
            && !name.contains("_rels")
        {
            names.push(name);
        }
    }
    names.sort_by_key(|name| {
        name.trim_start_matches("ppt/slides/slide")
            .trim_end_matches(".xml")
            .parse::<u32>()
            .unwrap_or(0)
    });
    names
}

#[cfg(test)]
#[path = "issue_4851_tests.rs"]
mod issue_4851_tests;

#[cfg(test)]
#[path = "issue_4851_package_tests.rs"]
mod issue_4851_package_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn package(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            for (name, content) in entries {
                zip.start_file(*name, options).expect("entry");
                zip.write_all(content.as_bytes()).expect("write");
            }
            zip.finish().expect("finish");
        }
        buf.into_inner()
    }

    fn deck(slide_ids: &[(&str, &str)]) -> Vec<u8> {
        let ids: String = slide_ids
            .iter()
            .enumerate()
            .map(|(index, (id, _))| {
                format!("<p:sldId id=\"{}\" r:id=\"{id}\"/>", 256 + index)
            })
            .collect();
        let presentation = format!(
            "<p:presentation xmlns:p=\"{PRESENTATION_NS}\" xmlns:r=\"{OFFICE_REL_NS}\">\
             <p:sldIdLst>{ids}</p:sldIdLst></p:presentation>"
        );
        let relationships: String = slide_ids
            .iter()
            .map(|(id, target)| {
                format!(
                    "<Relationship Id=\"{id}\" Type=\"{OFFICE_REL_NS}/slide\" Target=\"{target}\"/>"
                )
            })
            .collect();
        let rels = format!(
            "<Relationships xmlns=\"{PACKAGE_REL_NS}\">{relationships}</Relationships>"
        );
        let slide1 = format!("<p:sld xmlns:p=\"{PRESENTATION_NS}\">one</p:sld>");
        let slide2 = format!("<p:sld xmlns:p=\"{PRESENTATION_NS}\">two</p:sld>");
        package(&[
            ("ppt/presentation.xml", &presentation),
            ("ppt/_rels/presentation.xml.rels", &rels),
            ("ppt/slides/slide1.xml", &slide1),
            ("ppt/slides/slide2.xml", &slide2),
        ])
    }

    fn eleven_slide_manifest(line_feed_after_name: bool) -> Vec<u8> {
        let separator = if line_feed_after_name { "\n" } else { " " };
        let ids: String = (0..11)
            .map(|index| {
                format!(
                    "<p:sldId{separator}id=\"{}\" r:id=\"rId{}\"/>",
                    256 + index,
                    index + 1
                )
            })
            .collect();
        let presentation = format!(
            "<p:presentation xmlns:p=\"{PRESENTATION_NS}\" xmlns:r=\"{OFFICE_REL_NS}\"><p:sldIdLst>{ids}</p:sldIdLst></p:presentation>"
        );
        let relationships: String = (0..11)
            .map(|index| {
                format!(
                    "<Relationship Id=\"rId{}\" Type=\"{OFFICE_REL_NS}/slide\" Target=\"slides/slide{}.xml\"/>",
                    index + 1,
                    index + 1
                )
            })
            .collect();
        let rels = format!(
            "<Relationships xmlns=\"{PACKAGE_REL_NS}\">{relationships}</Relationships>"
        );
        let mut entries = vec![
            ("ppt/presentation.xml".to_string(), presentation),
            ("ppt/_rels/presentation.xml.rels".to_string(), rels),
        ];
        for index in 1..=11 {
            entries.push((
                format!("ppt/slides/slide{index}.xml"),
                format!("<p:sld xmlns:p=\"{PRESENTATION_NS}\"/>"),
            ));
        }
        let borrowed: Vec<(&str, &str)> = entries
            .iter()
            .map(|(name, content)| (name.as_str(), content.as_str()))
            .collect();
        package(&borrowed)
    }

    #[test]
    fn order_follows_the_slide_list_not_the_file_name() {
        let bytes = deck(&[("rId2", "slides/slide2.xml"), ("rId1", "slides/slide1.xml")]);
        assert_eq!(
            slide_part_names(&bytes).expect("order"),
            vec![
                "ppt/slides/slide2.xml".to_string(),
                "ppt/slides/slide1.xml".to_string()
            ]
        );
    }

    #[test]
    fn line_feed_after_slide_id_name_keeps_the_complete_manifest() {
        let baseline = slide_order(&eleven_slide_manifest(false)).expect("baseline order");
        let variant = slide_order(&eleven_slide_manifest(true)).expect("line-feed order");

        assert_eq!(variant, baseline);
        assert_eq!(variant.len(), 11);
        assert_eq!(
            variant
                .iter()
                .map(|slide| slide.key())
                .collect::<Vec<_>>(),
            (0..11)
                .map(|index| format!(
                    "pptx:{}:ppt/slides/slide{}.xml",
                    256 + index,
                    index + 1
                ))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn absolute_targets_are_normalised() {
        let bytes = deck(&[("rId1", "/ppt/slides/slide1.xml")]);
        assert_eq!(
            slide_part_names(&bytes).expect("order"),
            vec!["ppt/slides/slide1.xml".to_string()]
        );
    }

    #[test]
    fn whitespace_quotes_and_namespace_aliases_keep_the_same_order() {
        let presentation = "<x:presentation xmlns:x=\"http://schemas.openxmlformats.org/presentationml/2006/main\" \
            xmlns:r2=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\">\
            <x:sldIdLst>\n<x:sldId\tid='256' r2:id = 'rId2'/>\n<x:sldId id='257' r2:id='rId1'/></x:sldIdLst></x:presentation>";
        let rels = "<r:Relationships xmlns:r=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
            <r:Relationship\n Id='rId1'\n Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide' Target='slides/slide1.xml'/>\
            <r:Relationship Id='rId2' Type='http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide' Target='slides/slide2.xml'/></r:Relationships>";
        let bytes = package(&[
            ("ppt/presentation.xml", presentation),
            ("ppt/_rels/presentation.xml.rels", rels),
            ("ppt/slides/slide1.xml", "<p:sld>one</p:sld>"),
            ("ppt/slides/slide2.xml", "<p:sld>two</p:sld>"),
        ]);
        let order = slide_order(&bytes).expect("order");
        assert_eq!(
            order.iter().map(|slide| slide.part.as_str()).collect::<Vec<_>>(),
            vec!["ppt/slides/slide2.xml", "ppt/slides/slide1.xml"]
        );
        assert_eq!(
            order
                .iter()
                .map(|slide| slide.presentation_id.as_deref())
                .collect::<Vec<_>>(),
            vec![Some("256"), Some("257")]
        );
    }

    #[test]
    fn a_partial_manifest_is_an_error_not_a_shorter_deck() {
        let presentation = "<p:presentation><p:sldIdLst>\
            <p:sldId id=\"256\" r:id=\"rId1\"/><p:sldId id=\"257\" r:id=\"rId9\"/>\
            </p:sldIdLst></p:presentation>";
        let rels = "<Relationships><Relationship Id=\"rId1\" Type=\"slide\" Target=\"slides/slide1.xml\"/></Relationships>";
        let bytes = package(&[
            ("ppt/presentation.xml", presentation),
            ("ppt/_rels/presentation.xml.rels", rels),
            ("ppt/slides/slide1.xml", "<p:sld>one</p:sld>"),
        ]);
        let error = slide_order(&bytes).expect_err("missing relationship must fail");
        assert!(error.contains("rId9"), "{error}");
    }

    #[test]
    fn duplicate_relationship_ids_and_non_slide_targets_fail() {
        let duplicate = package(&[
            (
                "ppt/presentation.xml",
                "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>",
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide1.xml\"/></Relationships>",
            ),
            ("ppt/slides/slide1.xml", "<p:sld xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\">one</p:sld>"),
        ]);
        let error = slide_order(&duplicate).expect_err("duplicate id must fail");
        assert!(error.contains("duplicate"), "{error}");

        let non_slide = package(&[
            (
                "ppt/presentation.xml",
                "<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><p:sldIdLst><p:sldId id=\"256\" r:id=\"rId1\"/></p:sldIdLst></p:presentation>",
            ),
            (
                "ppt/_rels/presentation.xml.rels",
                "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slideLayouts/slideLayout1.xml\"/></Relationships>",
            ),
            (
                "ppt/slideLayouts/slideLayout1.xml",
                "<p:sldLayout xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>",
            ),
        ]);
        let error = slide_order(&non_slide).expect_err("non-slide target must fail");
        assert!(error.contains("not a slide"), "{error}");
    }

    #[test]
    fn a_package_without_a_slide_list_falls_back_to_the_file_names() {
        let bytes = package(&[
            ("ppt/slides/slide10.xml", "<p:sld/>"),
            ("ppt/slides/slide2.xml", "<p:sld/>"),
        ]);
        assert_eq!(
            slide_part_names(&bytes).expect("order"),
            vec![
                "ppt/slides/slide2.xml".to_string(),
                "ppt/slides/slide10.xml".to_string()
            ]
        );
    }
}
