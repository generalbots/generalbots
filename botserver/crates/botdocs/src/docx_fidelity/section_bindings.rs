//! Section page spans and effective header/footer bindings (#4258).
//!
//! Parsing stays in `sections.rs`; this child module turns the explicit
//! section references into physical page spans and inheritance-aware header /
//! footer bindings, and reports wrong-but-valid substitutions with the
//! affected section and pages.

use std::collections::BTreeMap;

use super::{
    attr_body, parse_relationships, resolve_target, section_summaries_from_document,
    HeaderFooterRef, SectionSummary,
};
use crate::math_omml_scan::next_tag;

/// Physical page span (1-based, inclusive) owned by one section. Word stores
/// page boundaries explicitly (`w:br w:type="page"` / `w:lastRenderedPageBreak`)
/// and section breaks (`w:sectPr` in `w:pPr` or `w:body`), so the span is
/// deterministic offline even without a layout engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionPageRange {
    pub section: usize,
    pub first_page: usize,
    pub last_page: usize,
}

/// Effective header/footer selection for one section after inheritance from
/// the previous section is applied. `variant` is `default`, `first` or `even`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderFooterBinding {
    pub section: usize,
    pub kind: String,
    pub variant: String,
    pub rel_id: String,
    pub target: String,
}

/// Computes 1-based physical page spans for each section in document order.
/// Every section owns at least one page; explicit page breaks and Word's
/// `lastRenderedPageBreak` markers advance the page counter within a section,
/// and each `w:sectPr` closes the current section.
pub fn section_page_ranges(document_xml: &str) -> Vec<SectionPageRange> {
    let mut ranges = Vec::new();
    // #4833 — plain documents have no page breaks, textboxes or tracked
    // deletions: every section is one page. Count section properties with a
    // cheap substring scan instead of a full tag walk per validation pass.
    if !document_xml.contains("<w:br")
        && !document_xml.contains("lastRenderedPageBreak")
        && !document_xml.contains("txbxContent")
        && !document_xml.contains("Fallback")
        && !document_xml.contains("<w:del")
        && !document_xml.contains("w:moveFrom")
        && !document_xml.contains("sectPrChange")
        && document_xml.contains("<w:sectPr")
    {
        let sections = document_xml.matches("<w:sectPr").count();
        for section in 0..sections {
            let page = section + 1;
            ranges.push(SectionPageRange {
                section,
                first_page: page,
                last_page: page,
            });
        }
        return ranges;
    }
    let mut pages_in_section = 1usize;
    let mut next_page = 1usize;
    let mut section_index = 0usize;
    let mut textbox_depth = 0usize;
    let mut fallback_depth = 0usize;
    let mut removed_depth = 0usize;
    let mut pos = 0usize;
    while let Some(tag) = next_tag(document_xml, pos) {
        pos = tag.end;
        if tag.closing {
            match tag.local {
                "txbxContent" => textbox_depth = textbox_depth.saturating_sub(1),
                "Fallback" => fallback_depth = fallback_depth.saturating_sub(1),
                "del" | "moveFrom" => removed_depth = removed_depth.saturating_sub(1),
                _ => {}
            }
            continue;
        }
        match tag.local {
            "txbxContent" => {
                if !tag.self_closing {
                    textbox_depth += 1;
                }
                continue;
            }
            "Fallback" => {
                if !tag.self_closing {
                    fallback_depth += 1;
                }
                continue;
            }
            "del" | "moveFrom" => {
                if !tag.self_closing {
                    removed_depth += 1;
                }
                continue;
            }
            _ => {}
        }
        if textbox_depth > 0 || fallback_depth > 0 || removed_depth > 0 {
            continue;
        }
        match tag.local {
            "br" => {
                let kind = attr_body(tag.body, "w:type").unwrap_or_default();
                if kind.eq_ignore_ascii_case("page") {
                    pages_in_section += 1;
                }
            }
            "lastRenderedPageBreak" => pages_in_section += 1,
            "sectPr" => {
                let first_page = next_page;
                let last_page = next_page + pages_in_section.saturating_sub(1);
                ranges.push(SectionPageRange {
                    section: section_index,
                    first_page,
                    last_page,
                });
                section_index += 1;
                next_page = last_page + 1;
                pages_in_section = 1;
            }
            _ => {}
        }
    }
    ranges
}

fn page_label(range: Option<&SectionPageRange>) -> String {
    match range {
        Some(range) => format!("pages {}-{}", range.first_page, range.last_page),
        None => "pages unknown".to_string(),
    }
}

fn numbering_note(section: Option<&SectionSummary>) -> String {
    let Some(section) = section else {
        return String::new();
    };
    let mut parts = Vec::new();
    if let Some(format) = &section.page_format {
        parts.push(format!("numbering {format}"));
    }
    if let Some(start) = &section.page_start {
        parts.push(format!("starting at {start}"));
    }
    if section.title_page {
        parts.push("titlePg".to_string());
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(", {}", parts.join(" "))
    }
}

pub(super) fn section_scope(
    sections: &[SectionSummary],
    ranges: &[SectionPageRange],
    index: usize,
) -> String {
    let range = ranges.iter().find(|range| range.section == index);
    let summary = sections.iter().find(|section| section.index == index);
    format!(
        "affects every page in section {} ({}{})",
        index + 1,
        page_label(range),
        numbering_note(summary)
    )
}

fn normalize_variant(reference_type: &str) -> String {
    let trimmed = reference_type.trim();
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_ascii_lowercase()
    }
}

/// Resolves every section's effective header/footer references, applying
/// Word's inheritance rule: a variant omitted by a section keeps the previous
/// section's reference (linked header/footer). Explicit references are never
/// rewritten back into the document; this is a read-only projection used for
/// diagnostics and negative-control checks.
pub fn effective_header_footer_bindings(
    document_xml: &str,
    rels_xml: Option<&str>,
) -> Vec<HeaderFooterBinding> {
    let rels = rels_xml.map(parse_relationships).unwrap_or_default();
    let mut bindings = Vec::new();
    let mut headers: BTreeMap<String, HeaderFooterRef> = BTreeMap::new();
    let mut footers: BTreeMap<String, HeaderFooterRef> = BTreeMap::new();
    for section in section_summaries_from_document(document_xml) {
        for reference in &section.headers {
            headers.insert(normalize_variant(&reference.reference_type), reference.clone());
        }
        for reference in &section.footers {
            footers.insert(normalize_variant(&reference.reference_type), reference.clone());
        }
        for (kind, map) in [("header", &headers), ("footer", &footers)] {
            for (variant, reference) in map {
                let target = match rels.get(&reference.rel_id) {
                    Some((_, target)) => resolve_target(target),
                    None => format!("<unresolved:{}>", reference.rel_id),
                };
                bindings.push(HeaderFooterBinding {
                    section: section.index,
                    kind: kind.to_string(),
                    variant: variant.clone(),
                    rel_id: reference.rel_id.clone(),
                    target,
                });
            }
        }
    }
    bindings
}

/// Compares effective header/footer bindings between the original and patched
/// document. A wrong-but-valid footer replacement (existing `ftr` part, valid
/// footer relationship) is reported with the affected section and pages.
pub(crate) fn compare_header_footer_bindings(
    before_document: &str,
    before_rels: Option<&str>,
    after_document: &str,
    after_rels: Option<&str>,
) -> Vec<String> {
    let before: BTreeMap<(usize, String, String), HeaderFooterBinding> =
        effective_header_footer_bindings(before_document, before_rels)
            .into_iter()
            .map(|binding| {
                (
                    (binding.section, binding.kind.clone(), binding.variant.clone()),
                    binding,
                )
            })
            .collect();
    let after: BTreeMap<(usize, String, String), HeaderFooterBinding> =
        effective_header_footer_bindings(after_document, after_rels)
            .into_iter()
            .map(|binding| {
                (
                    (binding.section, binding.kind.clone(), binding.variant.clone()),
                    binding,
                )
            })
            .collect();
    let sections = section_summaries_from_document(after_document);
    let ranges = section_page_ranges(after_document);
    let mut keys: Vec<(usize, String, String)> = before.keys().cloned().collect();
    keys.extend(after.keys().cloned());
    keys.sort();
    keys.dedup();
    let mut errors = Vec::new();
    for key in keys {
        let (section_index, kind, variant) = key;
        let scope = section_scope(&sections, &ranges, section_index);
        match (
            before.get(&(section_index, kind.clone(), variant.clone())),
            after.get(&(section_index, kind.clone(), variant.clone())),
        ) {
            (Some(old), Some(new)) if old == new => {}
            (Some(old), Some(new)) => errors.push(format!(
                "section {} {} {} binding changed from relationship {} targeting {} to relationship {} targeting {} ({scope})",
                section_index + 1,
                kind,
                variant,
                old.rel_id,
                old.target,
                new.rel_id,
                new.target
            )),
            (Some(old), None) => errors.push(format!(
                "section {} {} {} binding removed (was relationship {} targeting {}) ({scope})",
                section_index + 1,
                kind,
                variant,
                old.rel_id,
                old.target
            )),
            (None, Some(new)) => errors.push(format!(
                "section {} {} {} binding added (relationship {} targeting {}) ({scope})",
                section_index + 1,
                kind,
                variant,
                new.rel_id,
                new.target
            )),
            (None, None) => {}
        }
    }
    errors
}
