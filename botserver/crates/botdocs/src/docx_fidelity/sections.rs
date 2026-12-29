//! DOCX section, header/footer reference and relationship summaries (#4258).
//!
//! Sections live either in a paragraph's `w:pPr/w:sectPr` (a section break) or
//! as the final `w:body/w:sectPr`. Omitted `w:headerReference` /
//! `w:footerReference` elements encode inheritance from the previous section,
//! so the summary records only what each section explicitly carries and
//! preserves the exact order. The raw `w:sectPr` is retained too so no paper,
//! margin, column, line-numbering or page-numbering attribute can drift.

use std::collections::BTreeMap;

use crate::docx_fidelity::fingerprint::outer_elements;
use crate::math_omml_scan::next_tag;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderFooterRef {
    pub reference_type: String,
    pub rel_id: String,
}

#[path = "section_bindings.rs"]
mod bindings;

pub use bindings::{
    effective_header_footer_bindings, section_page_ranges, HeaderFooterBinding, SectionPageRange,
};
pub(crate) use bindings::compare_header_footer_bindings;
use bindings::section_scope;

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
    pub page_numbering: Option<String>,
    pub title_page: bool,
    pub section_type: Option<String>,
    pub columns: Option<String>,
    pub columns_xml: Option<String>,
    pub margins: Option<String>,
    pub page_size_xml: Option<String>,
    pub raw_xml: String,
}

fn tag_body(tag: &str) -> &str {
    tag.trim_start_matches('<')
        .trim_end_matches('>')
        .trim_end_matches('/')
}

fn attr_local_matches(attr_name: &str, wanted: &str) -> bool {
    if attr_name == wanted {
        return true;
    }
    match attr_name.rsplit_once(':') {
        Some((_, local)) => local == wanted,
        None => false,
    }
}

/// Namespace-prefix-tolerant attribute lookup on a tag body.
pub(crate) fn attr_body(body: &str, wanted: &str) -> Option<String> {
    let local = wanted.rsplit_once(':').map(|(_, local)| local).unwrap_or(wanted);
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'/' {
        pos += 1;
    }
    while pos < bytes.len() {
        while pos < bytes.len()
            && (bytes[pos].is_ascii_whitespace() || bytes[pos] == b'/')
        {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let name_start = pos;
        while pos < bytes.len()
            && !bytes[pos].is_ascii_whitespace()
            && bytes[pos] != b'='
            && bytes[pos] != b'/'
        {
            pos += 1;
        }
        if name_start == pos {
            pos += 1;
            continue;
        }
        let attr_name = &body[name_start..pos];
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'=' {
            continue;
        }
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let value = if bytes[pos] == b'"' || bytes[pos] == b'\'' {
            let quote = bytes[pos];
            pos += 1;
            let value_start = pos;
            while pos < bytes.len() && bytes[pos] != quote {
                pos += 1;
            }
            let value = &body[value_start..pos];
            if pos < bytes.len() {
                pos += 1;
            }
            value
        } else {
            let value_start = pos;
            while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            body[value_start..pos].trim_end_matches('/')
        };
        if attr_local_matches(attr_name, local) {
            return Some(value.to_string());
        }
    }
    None
}

fn attr(tag: &str, wanted: &str) -> Option<String> {
    attr_body(tag_body(tag), wanted)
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

/// Whether `word/settings.xml` enables odd/even header pairs.
pub fn even_and_odd_headers_enabled(settings_xml: &str) -> bool {
    let mut pos = 0usize;
    while let Some(tag) = next_tag(settings_xml, pos) {
        pos = tag.end;
        if tag.closing || tag.local != "evenAndOddHeaders" {
            continue;
        }
        let value = attr_body(tag.body, "w:val").unwrap_or_default();
        return !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        );
    }
    false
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
        page_numbering: None,
        title_page: false,
        section_type: None,
        columns: None,
        columns_xml: None,
        margins: None,
        page_size_xml: None,
        raw_xml: raw.to_string(),
    };
    let mut pos = 0usize;
    while let Some(tag) = next_tag(raw, pos) {
        pos = tag.end;
        if tag.closing {
            continue;
        }
        match tag.local {
            "headerReference" => summary.headers.push(HeaderFooterRef {
                reference_type: attr_body(tag.body, "w:type").unwrap_or_default(),
                rel_id: attr_body(tag.body, "r:id").unwrap_or_default(),
            }),
            "footerReference" => summary.footers.push(HeaderFooterRef {
                reference_type: attr_body(tag.body, "w:type").unwrap_or_default(),
                rel_id: attr_body(tag.body, "r:id").unwrap_or_default(),
            }),
            "pgSz" => {
                summary.page_width = attr_body(tag.body, "w:w");
                summary.page_height = attr_body(tag.body, "w:h");
                summary.orientation = attr_body(tag.body, "w:orient");
                summary.page_size_xml = Some(tag.body.trim().to_string());
            }
            "pgNumType" => {
                summary.page_start = attr_body(tag.body, "w:start");
                summary.page_format = attr_body(tag.body, "w:fmt");
                summary.page_numbering = Some(tag.body.trim().to_string());
            }
            "titlePg" => summary.title_page = truthy_tag(tag.body),
            "type" => summary.section_type = attr_body(tag.body, "w:val"),
            "cols" => {
                summary.columns = attr_body(tag.body, "w:num");
                summary.columns_xml = Some(tag.body.trim().to_string());
            }
            "pgMar" => summary.margins = Some(tag.body.trim().to_string()),
            _ => {}
        }
    }
    summary
}

pub fn section_summaries_from_document(document_xml: &str) -> Vec<SectionSummary> {
    if !document_xml.contains("sectPr") {
        return Vec::new();
    }
    // #4833 — generated documents carry exactly one body-level `<w:sectPr>`.
    // Slice it directly instead of walking every paragraph tag in the part.
    if !document_xml.contains("sectPrChange")
        && document_xml.matches("<w:sectPr").count() == 1
    {
        if let Some(start) = document_xml.find("<w:sectPr") {
            if document_xml[start..].starts_with("<w:sectPr/>")
                || document_xml[start..].starts_with("<w:sectPr />")
            {
                let end = document_xml[start..].find('>').map(|rel| start + rel + 1);
                if let Some(end) = end {
                    return vec![section_summary(0, &document_xml[start..end])];
                }
            }
            if let Some(close_rel) = document_xml[start..].find("</w:sectPr>") {
                let end = start + close_rel + "</w:sectPr>".len();
                return vec![section_summary(0, &document_xml[start..end])];
            }
        }
    }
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
        let id = attr_body(tag.body, "Id").unwrap_or_default();
        let kind = attr_body(tag.body, "Type").unwrap_or_default();
        let target = attr_body(tag.body, "Target").unwrap_or_default();
        if !id.is_empty() {
            out.insert(id, (kind, target));
        }
    }
    out
}

fn resolve_target(target: &str) -> String {
    let trimmed = target.trim();
    let raw = if let Some(stripped) = trimmed.strip_prefix('/') {
        stripped.to_string()
    } else if trimmed.starts_with("word/") {
        trimmed.to_string()
    } else {
        format!("word/{trimmed}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in raw.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// Validates every explicit header/footer reference against relationships and
/// package parts. Diagnostics name the affected section and physical pages
/// ("affects every page in section N (pages A-B)").
pub(crate) fn validate_section_relationships(
    document_xml: &str,
    rels_xml: Option<&str>,
    parts: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    let rels = rels_xml.map(parse_relationships).unwrap_or_default();
    let sections = section_summaries_from_document(document_xml);
    let ranges = section_page_ranges(document_xml);
    for section in &sections {
        let scope = section_scope(&sections, &ranges, section.index);
        for (label, references) in [
            ("header", &section.headers),
            ("footer", &section.footers),
        ] {
            for reference in references {
                let Some((kind, target)) = rels.get(&reference.rel_id) else {
                    errors.push(format!(
                        "section {} {} {} reference {} has no relationship ({scope})",
                        section.index + 1,
                        reference.reference_type,
                        label,
                        reference.rel_id
                    ));
                    continue;
                };
                let expected_kind_suffix = format!("/{label}");
                if !kind.to_ascii_lowercase().ends_with(&expected_kind_suffix) {
                    errors.push(format!(
                        "section {} {} {} reference {} points at relationship type {kind} ({scope})",
                        section.index + 1,
                        reference.reference_type,
                        label,
                        reference.rel_id
                    ));
                }
                let resolved = resolve_target(target);
                match parts.get(&resolved) {
                    None => errors.push(format!(
                        "section {} {} {} reference {} targets missing part {resolved} ({scope})",
                        section.index + 1,
                        reference.reference_type,
                        label,
                        reference.rel_id
                    )),
                    Some(bytes) => {
                        let text = String::from_utf8_lossy(bytes);
                        let root = next_tag(&text, 0).map(|tag| tag.local.to_string());
                        let expected = if label == "header" { "hdr" } else { "ftr" };
                        if root.as_deref() != Some(expected) {
                            errors.push(format!(
                                "section {} {} {} reference {} targets part {resolved} with root {:?} instead of {expected} ({scope})",
                                section.index + 1,
                                reference.reference_type,
                                label,
                                reference.rel_id,
                                root
                            ));
                        }
                    }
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

pub(crate) fn compare_section_summaries(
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
        if old == new {
            continue;
        }
        let mut specific = false;
        if old.headers != new.headers {
            specific = true;
            errors.push(format!(
                "section {} header references changed ({:?} -> {:?})",
                old.index, old.headers, new.headers
            ));
        }
        if old.footers != new.footers {
            specific = true;
            errors.push(format!(
                "section {} footer references changed ({:?} -> {:?})",
                old.index, old.footers, new.footers
            ));
        }
        if old.page_start != new.page_start
            || old.page_format != new.page_format
            || old.page_numbering != new.page_numbering
        {
            specific = true;
            errors.push(format!("section {} page numbering changed", old.index));
        }
        if old.page_width != new.page_width
            || old.page_height != new.page_height
            || old.orientation != new.orientation
            || old.page_size_xml != new.page_size_xml
        {
            specific = true;
            errors.push(format!("section {} page size/orientation changed", old.index));
        }
        if old.title_page != new.title_page {
            specific = true;
            errors.push(format!("section {} titlePg changed", old.index));
        }
        if old.section_type != new.section_type {
            specific = true;
            errors.push(format!("section {} section break type changed", old.index));
        }
        if old.columns != new.columns || old.columns_xml != new.columns_xml {
            specific = true;
            errors.push(format!("section {} columns changed", old.index));
        }
        if old.margins != new.margins {
            specific = true;
            errors.push(format!("section {} margins changed", old.index));
        }
        if !specific && old.raw_xml != new.raw_xml {
            errors.push(format!("section {} section properties changed", old.index));
        }
    }
    errors
}

#[cfg(test)]
#[path = "sections_tests.rs"]
mod tests;
