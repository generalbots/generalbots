//! Package-level section, header/footer, numbering and part preservation
//! validation (#4258, also guards #4256/#4257 review parts).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use crate::docx_fidelity::validate::{outer_elements, validate_document_preservation};
use crate::math_omml_scan::{next_tag, tag_attr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderFooterRef {
    pub reference_type: String,
    pub rel_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionSummary {
    pub index: usize,
    pub headers: Vec<HeaderFooterRef>,
    pub footers: Vec<HeaderFooterRef>,
    pub page_width: Option<String>,
    pub page_height: Option<String>,
    pub orientation: Option<String>,
    pub page_start: Option<String>,
    pub page_format: Option<String>,
    pub title_page: bool,
    pub section_type: Option<String>,
    pub columns: Option<String>,
    pub margins: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRestart {
    pub num_id: String,
    pub abstract_id: Option<String>,
    pub level_overrides: Vec<String>,
}

fn tag_body(tag: &str) -> &str {
    tag.trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/')
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let body = tag_body(tag);
    tag_attr(body, name).map(str::to_string)
}

fn truthy_tag(tag: &str) -> bool {
    match attr(tag, "w:val") {
        Some(value) => !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        ),
        None => true,
    }
}

fn read_parts(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes.to_vec())).map_err(|e| format!("open zip: {e}"))?;
    let mut parts = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("zip entry {index}: {e}"))?;
        let name = entry.name().map(str::to_string).unwrap_or_default();
        let mut content = Vec::new();
        entry
            .read_to_end(&mut content)
            .map_err(|e| format!("read {name}: {e}"))?;
        parts.insert(name, content);
    }
    Ok(parts)
}

fn part_string<'a>(parts: &'a BTreeMap<String, Vec<u8>>, name: &str) -> Option<String> {
    parts
        .get(name)
        .map(|bytes| String::from_utf8_lossy(bytes).to_string())
}

fn section_summary(index: usize, raw: &str) -> SectionSummary {
    let mut summary = SectionSummary {
        index,
        headers: Vec::new(),
        footers: Vec::new(),
        page_width: None,
        page_height: None,
        orientation: None,
        page_start: None,
        page_format: None,
        title_page: false,
        section_type: None,
        columns: None,
        margins: None,
    };
    let mut pos = 0usize;
    while let Some(tag) = next_tag(raw, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        let name = tag.local;
        match name {
            "headerReference" => summary.headers.push(HeaderFooterRef {
                reference_type: attr(tag.body, "w:type").unwrap_or_default(),
                rel_id: attr(tag.body, "r:id").unwrap_or_default(),
            }),
            "footerReference" => summary.footers.push(HeaderFooterRef {
                reference_type: attr(tag.body, "w:type").unwrap_or_default(),
                rel_id: attr(tag.body, "r:id").unwrap_or_default(),
            }),
            "pgSz" => {
                summary.page_width = attr(tag.body, "w:w");
                summary.page_height = attr(tag.body, "w:h");
                summary.orientation = attr(tag.body, "w:orient");
            }
            "pgNumType" => {
                summary.page_start = attr(tag.body, "w:start");
                summary.page_format = attr(tag.body, "w:fmt");
            }
            "titlePg" => summary.title_page = truthy_tag(tag.body),
            "type" => summary.section_type = attr(tag.body, "w:val"),
            "cols" => summary.columns = attr(tag.body, "w:num"),
            "pgMar" => summary.margins = Some(tag.body.trim().to_string()),
            _ => {}
        }
    }
    summary
}

pub fn section_summaries_from_document(document_xml: &str) -> Vec<SectionSummary> {
    outer_elements(document_xml, &["sectPr"])
        .iter()
        .enumerate()
        .map(|(index, raw)| section_summary(index, raw))
        .collect()
}

fn parse_relationships(rels_xml: &str) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(rels_xml, pos) {
        pos = tag.end;
        if tag.closing || tag.local != "Relationship" {
            continue;
        }
        let body = tag.body;
        let id = tag_attr(body, "Id").unwrap_or("");
        let kind = tag_attr(body, "Type").unwrap_or("");
        let target = tag_attr(body, "Target").unwrap_or("");
        if !id.is_empty() {
            out.insert(id.to_string(), (kind.to_string(), target.to_string()));
        }
    }
    out
}

fn resolve_target(target: &str) -> String {
    let trimmed = target.trim();
    if let Some(stripped) = trimmed.strip_prefix('/') {
        return stripped.to_string();
    }
    if trimmed.starts_with("word/") {
        return trimmed.to_string();
    }
    format!("word/{trimmed}")
}

fn validate_section_relationships(
    document_xml: &str,
    rels_xml: Option<&str>,
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    let rels = rels_xml.map(parse_relationships).unwrap_or_default();
    for section in section_summaries_from_document(document_xml) {
        for (label, references) in [
            ("header", &section.headers),
            ("footer", &section.footers),
        ] {
            for reference in references {
                let Some((kind, target)) = rels.get(&reference.rel_id) else {
                    errors.push(format!(
                        "section {} {} {} reference {} has no relationship",
                        section.index, reference.reference_type, label, reference.rel_id
                    ));
                    continue;
                };
                if !kind.to_ascii_lowercase().contains(label) {
                    errors.push(format!(
                        "section {} {} {} reference {} points at relationship type {kind}",
                        section.index, reference.reference_type, label, reference.rel_id
                    ));
                }
                let resolved = resolve_target(target);
                if !parts.contains_key(&resolved) {
                    errors.push(format!(
                        "section {} {} {} reference {} targets missing part {resolved}",
                        section.index, reference.reference_type, label, reference.rel_id
                    ));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn compare_section_summaries(
    before: &[SectionSummary],
    after: &[SectionSummary],
) -> Vec<String> {
    let mut errors = Vec::new();
    if before.len() != after.len() {
        errors.push(format!(
            "section count changed from {} to {}",
            before.len(),
            after.len()
        ));
        return errors;
    }
    for (old, new) in before.iter().zip(after.iter()) {
        if old != new {
            if old.headers != new.headers {
                errors.push(format!(
                    "section {} header references changed ({:?} -> {:?})",
                    old.index, old.headers, new.headers
                ));
            }
            if old.footers != new.footers {
                errors.push(format!(
                    "section {} footer references changed ({:?} -> {:?})",
                    old.index, old.footers, new.footers
                ));
            }
            if old.page_start != new.page_start || old.page_format != new.page_format {
                errors.push(format!("section {} page numbering changed", old.index));
            }
            if old.page_width != new.page_width
                || old.page_height != new.page_height
                || old.orientation != new.orientation
            {
                errors.push(format!("section {} page size/orientation changed", old.index));
            }
            if old.title_page != new.title_page {
                errors.push(format!("section {} titlePg changed", old.index));
            }
            if old.section_type != new.section_type {
                errors.push(format!("section {} section break type changed", old.index));
            }
            if old.columns != new.columns {
                errors.push(format!("section {} columns changed", old.index));
            }
            if old.margins != new.margins {
                errors.push(format!("section {} margins changed", old.index));
            }
        }
    }
    errors
}

/// Parses list restart overrides from `word/numbering.xml`.
pub fn list_restarts_from_numbering(numbering_xml: &str) -> Vec<ListRestart> {
    let mut result = Vec::new();
    let mut pos = 0usize;
    let mut current: Option<ListRestart> = None;
    let mut pending_override = false;
    while let Some(tag) = next_tag(numbering_xml, pos) {
        pos = tag.end;
        match tag.local {
            "num" => {
                if tag.opening && !tag.self_closing {
                    let num_id = attr(tag.body, "w:numId").unwrap_or_default();
                    current = Some(ListRestart {
                        num_id,
                        abstract_id: None,
                        level_overrides: Vec::new(),
                    });
                } else if tag.closing {
                    if let Some(item) = current.take() {
                        result.push(item);
                    }
                }
            }
            "abstractNumId" => {
                if let Some(item) = current.as_mut() {
                    item.abstract_id = attr(tag.body, "w:val");
                }
            }
            "lvlOverride" => {
                if !tag.closing {
                    pending_override = true;
                    if let Some(item) = current.as_mut() {
                        item.level_overrides
                            .push(tag.body.trim().to_string());
                    }
                }
            }
            "startOverride" | "lvl" => {
                if pending_override && !tag.closing {
                    if let Some(item) = current.as_mut() {
                        if let Some(last) = item.level_overrides.last_mut() {
                            last.push('|');
                            last.push_str(tag.body.trim());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    result
}

fn settings_parity(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    let mut errors = Vec::new();
    match (
        part_string(before, "word/settings.xml"),
        part_string(after, "word/settings.xml"),
    ) {
        (Some(old), Some(new)) if old != new => {
            errors.push("word/settings.xml changed (evenAndOddHeaders/titlePg parity)".to_string());
        }
        (Some(_), None) => errors.push("word/settings.xml removed".to_string()),
        (None, Some(_)) => errors.push("word/settings.xml added".to_string()),
        _ => {}
    }
    errors
}

/// Validates that a patched package changes only `word/document.xml` and keeps
/// every section, relationship, numbering part, review part and floating
/// anchor intact.
pub fn validate_package_fidelity(before: &[u8], after: &[u8]) -> Result<(), Vec<String>> {
    let before_parts = read_parts(before).map_err(|error| vec![error])?;
    let after_parts = read_parts(after).map_err(|error| vec![error])?;
    let mut errors = Vec::new();
    let names: BTreeSet<&String> = before_parts.keys().chain(after_parts.keys()).collect();
    for name in names {
        match (before_parts.get(name), after_parts.get(name)) {
            (Some(old), Some(new)) if old == new => {}
            (Some(_), Some(_)) if name == "word/document.xml" => {}
            (Some(_), Some(_)) => errors.push(format!("part modified: {name}")),
            (Some(_), None) => errors.push(format!("part removed: {name}")),
            (None, Some(_)) => errors.push(format!("part added: {name}")),
            (None, None) => {}
        }
    }
    let before_doc = part_string(&before_parts, "word/document.xml");
    let after_doc = part_string(&after_parts, "word/document.xml");
    if let (Some(old_doc), Some(new_doc)) = (before_doc.as_deref(), after_doc.as_deref()) {
        if old_doc != new_doc {
            if let Err(error) = validate_document_preservation(old_doc, new_doc) {
                errors.push(error);
            }
        }
        let old_sections = section_summaries_from_document(old_doc);
        let new_sections = section_summaries_from_document(new_doc);
        errors.extend(compare_section_summaries(&old_sections, &new_sections));
        let before_rels = part_string(&before_parts, "word/_rels/document.xml.rels");
        let after_rels = part_string(&after_parts, "word/_rels/document.xml.rels");
        if let Err(mut problems) =
            validate_section_relationships(new_doc, after_rels.as_deref(), &after_parts)
        {
            errors.append(&mut problems);
        }
        if old_rels != after_rels {
            errors.push("word/_rels/document.xml.rels changed".to_string());
        }
        if let Some(rels) = before_rels.as_deref() {
            if let Err(mut problems) =
                validate_section_relationships(old_doc, Some(rels), &before_parts)
            {
                errors.append(&mut problems);
            }
        }
    }
    errors.extend(settings_parity(&before_parts, &after_parts));
    if let (Some(old), Some(new)) = (
        part_string(&before_parts, "word/numbering.xml"),
        part_string(&after_parts, "word/numbering.xml"),
    ) {
        if old != new {
            errors.push("word/numbering.xml changed (list restarts)".to_string());
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Convenience wrapper used by tests and audit tools: summarises every section
/// in a DOCX package and validates its header/footer relationships.
pub fn validate_sections_in_package(bytes: &[u8]) -> Result<Vec<SectionSummary>, Vec<String>> {
    let parts = read_parts(bytes).map_err(|error| vec![error])?;
    let document = part_string(&parts, "word/document.xml")
        .ok_or_else(|| vec!["missing word/document.xml".to_string()])?;
    let rels = part_string(&parts, "word/_rels/document.xml.rels");
    validate_section_relationships(&document, rels.as_deref(), &parts)?;
    Ok(section_summaries_from_document(&document))
}
