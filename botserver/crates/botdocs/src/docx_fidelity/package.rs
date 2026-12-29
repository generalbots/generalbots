//! Package-level section, header/footer, numbering and part preservation
//! validation (#4258, also guards #4256/#4257 review parts).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use crate::docx_fidelity::notes::validate_note_parts;
use crate::docx_fidelity::sections::{
    attr_body, compare_header_footer_bindings, compare_section_summaries,
    validate_section_relationships,
};
use crate::docx_fidelity::validate::validate_document_preservation;
use crate::math_omml_scan::next_tag;

pub use crate::docx_fidelity::sections::{
    effective_header_footer_bindings, even_and_odd_headers_enabled, section_page_ranges,
    section_summaries_from_document, HeaderFooterBinding, HeaderFooterRef, SectionPageRange,
    SectionSummary,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRestart {
    pub num_id: String,
    pub abstract_id: Option<String>,
    pub level_overrides: Vec<String>,
}

fn read_parts(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    read_parts_skipping(bytes, None)
}

/// #4833 — read package parts, optionally leaving `word/document.xml`
/// compressed when the caller already has its decompressed text. The save
/// path reads that part several times; skipping the duplicate inflate keeps
/// the package validation bounded on large documents.
fn read_parts_skipping(
    bytes: &[u8],
    skip: Option<&str>,
) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut archive =
        zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("open zip: {e}"))?;
    let mut parts = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("zip entry {index}: {e}"))?;
        let name = entry
            .name()
            .map_err(|e| format!("zip entry {index} name: {e}"))?
            .to_string();
        if skip == Some(name.as_str()) {
            continue;
        }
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

/// Parses list restart overrides from `word/numbering.xml`.
///
/// Each `<w:num>` keeps its abstract numbering id and every
/// `<w:lvlOverride>` (including an explicit `<w:startOverride>` and any
/// embedded `<w:lvl>` definition) in document order. The previous state
/// machine never reset on `</w:lvlOverride>`, so levels of a following
/// abstract definition leaked into the last list restart.
pub fn list_restarts_from_numbering(numbering_xml: &str) -> Vec<ListRestart> {
    let mut result = Vec::new();
    let mut current: Option<ListRestart> = None;
    let mut override_depth = 0usize;
    let mut override_text = String::new();
    let mut pos = 0usize;
    while let Some(tag) = next_tag(numbering_xml, pos) {
        pos = tag.end;
        match tag.local {
            "num" => {
                if tag.opening && !tag.self_closing {
                    current = Some(ListRestart {
                        num_id: attr_body(tag.body, "w:numId").unwrap_or_default(),
                        abstract_id: None,
                        level_overrides: Vec::new(),
                    });
                    override_depth = 0;
                    override_text.clear();
                } else if tag.closing {
                    if let Some(item) = current.take() {
                        result.push(item);
                    }
                    override_depth = 0;
                    override_text.clear();
                }
            }
            "abstractNumId" => {
                if override_depth == 0 {
                    if let Some(item) = current.as_mut() {
                        item.abstract_id = attr_body(tag.body, "w:val");
                    }
                }
            }
            "lvlOverride" => {
                if current.is_none() {
                    continue;
                }
                if tag.self_closing {
                    if override_depth == 0 {
                        if let Some(item) = current.as_mut() {
                            item.level_overrides.push(tag.body.trim().to_string());
                        }
                    }
                    continue;
                }
                if tag.closing {
                    if override_depth > 0 {
                        override_depth -= 1;
                        if override_depth == 0 {
                            if let Some(item) = current.as_mut() {
                                item.level_overrides.push(std::mem::take(&mut override_text));
                            }
                        }
                    }
                    continue;
                }
                if override_depth == 0 {
                    override_text.clear();
                    override_text.push_str(tag.body.trim());
                } else {
                    override_text.push('|');
                    override_text.push_str(tag.body.trim());
                }
                override_depth += 1;
            }
            _ if override_depth > 0 && !tag.closing => {
                override_text.push('|');
                override_text.push_str(tag.body.trim());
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
            if even_and_odd_headers_enabled(&old) != even_and_odd_headers_enabled(&new) {
                errors.push(
                    "word/settings.xml evenAndOddHeaders/titlePg parity changed".to_string(),
                );
            } else {
                errors.push("word/settings.xml changed (evenAndOddHeaders/titlePg parity)".to_string());
            }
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
    validate_package_with(before, after, validate_document_preservation)
}

pub(crate) fn validate_package_with(
    before: &[u8],
    after: &[u8],
    validate_body: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<(), Vec<String>> {
    let before_parts = read_parts(before).map_err(|error| vec![error])?;
    let after_parts = read_parts(after).map_err(|error| vec![error])?;
    let before_doc = part_string(&before_parts, "word/document.xml");
    let after_doc = part_string(&after_parts, "word/document.xml");
    validate_package_parts(
        &before_parts,
        &after_parts,
        before_doc.as_deref(),
        after_doc.as_deref(),
        validate_body,
    )
}

/// #4833 — package validation when the caller already holds both decompressed
/// document parts. Avoids inflating `word/document.xml` twice more from the
/// ZIP containers on every save.
pub(crate) fn validate_package_with_document(
    before: &[u8],
    after: &[u8],
    before_doc: &str,
    after_doc: &str,
    validate_body: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<(), Vec<String>> {
    let before_parts = read_parts_skipping(before, Some("word/document.xml"))
        .map_err(|error| vec![error])?;
    let after_parts = read_parts_skipping(after, Some("word/document.xml"))
        .map_err(|error| vec![error])?;
    validate_package_parts(
        &before_parts,
        &after_parts,
        Some(before_doc),
        Some(after_doc),
        validate_body,
    )
}

fn validate_package_parts(
    before_parts: &BTreeMap<String, Vec<u8>>,
    after_parts: &BTreeMap<String, Vec<u8>>,
    old_doc: Option<&str>,
    new_doc: Option<&str>,
    validate_body: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    let before_names: BTreeSet<&str> = before_parts.keys().map(String::as_str).collect();
    let after_names: BTreeSet<&str> = after_parts.keys().map(String::as_str).collect();
    for name in before_names.union(&after_names) {
        match (before_parts.get(*name), after_parts.get(*name)) {
            (Some(old), Some(new)) if old == new => {}
            (Some(_), Some(_)) if *name == "word/document.xml" => {}
            (Some(_), Some(_)) => errors.push(format!("part modified: {name}")),
            (Some(_), None) => errors.push(format!("part removed: {name}")),
            (None, Some(_)) => errors.push(format!("part added: {name}")),
            (None, None) => {}
        }
    }
    if let (Some(old_doc), Some(new_doc)) = (old_doc, new_doc) {
        if old_doc != new_doc {
            if let Err(error) = validate_body(old_doc, new_doc) {
                errors.push(error);
            }
        }
        let old_sections = section_summaries_from_document(old_doc);
        let new_sections = section_summaries_from_document(new_doc);
        errors.extend(compare_section_summaries(&old_sections, &new_sections));
        let before_rels = part_string(before_parts, "word/_rels/document.xml.rels");
        let after_rels = part_string(after_parts, "word/_rels/document.xml.rels");
        errors.extend(compare_header_footer_bindings(
            old_doc,
            before_rels.as_deref(),
            new_doc,
            after_rels.as_deref(),
        ));
        for (label, document, rels, parts) in [
            ("before", old_doc, before_rels.as_deref(), before_parts),
            ("after", new_doc, after_rels.as_deref(), after_parts),
        ] {
            if let Err(problems) = validate_note_parts(document, rels, parts) {
                for problem in problems {
                    errors.push(format!("{label} note: {problem}"));
                }
            }
        }
        if let Err(mut problems) =
            validate_section_relationships(new_doc, after_rels.as_deref(), after_parts)
        {
            errors.append(&mut problems);
        }
        if before_rels != after_rels {
            errors.push("word/_rels/document.xml.rels changed".to_string());
        }
        if let Some(rels) = before_rels.as_deref() {
            if let Err(mut problems) =
                validate_section_relationships(old_doc, Some(rels), before_parts)
            {
                errors.append(&mut problems);
            }
        }
        if let Err(problem) =
            crate::docx_fidelity::review::validate_comment_parts(before_parts, old_doc)
        {
            errors.push(problem);
        }
        if let Err(problem) =
            crate::docx_fidelity::review::validate_comment_parts(after_parts, new_doc)
        {
            errors.push(problem);
        }
    }
    errors.extend(settings_parity(before_parts, after_parts));
    if let (Some(old), Some(new)) = (
        part_string(before_parts, "word/numbering.xml"),
        part_string(after_parts, "word/numbering.xml"),
    ) {
        if old != new {
            if list_restarts_from_numbering(&old) != list_restarts_from_numbering(&new) {
                errors.push("word/numbering.xml changed (list restarts)".to_string());
            } else {
                errors.push("word/numbering.xml changed (numbering overrides)".to_string());
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Focused review-part validation before a body patch is written (#4256).
pub(crate) fn validate_review_parts(original: &[u8], patched_xml: &str) -> Result<(), String> {
    // #4833 — plain patched documents with no comment anchors, comment parts
    // or comment relationships cannot detach a review part. Check the ZIP
    // directory and small rels part without inflating media/document XML.
    let has_comment_anchor = patched_xml.contains("commentRangeStart")
        || patched_xml.contains("commentRangeEnd")
        || patched_xml.contains("commentReference");
    if !has_comment_anchor {
        let names = botcore::office_zip::part_names(original)
            .map_err(|error| format!("review package unreadable: {error}"))?;
        let has_comment_part = names.iter().any(|name| name.starts_with("word/comments"));
        if !has_comment_part {
            let rels = botcore::office_zip::read_part_text(
                original,
                "word/_rels/document.xml.rels",
            )
            .ok()
            .flatten()
            .unwrap_or_default();
            if !rels.contains("comments") {
                return Ok(());
            }
        }
    }
    let parts = read_parts(original).map_err(|error| format!("review package unreadable: {error}"))?;
    crate::docx_fidelity::review::validate_comment_parts(&parts, patched_xml)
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

#[cfg(test)]
#[path = "package_tests.rs"]
mod tests;
