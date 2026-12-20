//! DOCX section header/footer binding comparison (#4258).
//!
//! Tracks the effective `default`/`first`/`even` header and footer selection
//! per section (including Word's inheritance of omitted references) and the
//! physical page span each section owns. The #4247 fidelity comparator uses
//! this to report a wrong-but-valid footer relationship substitution with the
//! affected section and pages.

use std::collections::BTreeMap;

use super::package::{Delta, Package};
use super::xml::XNode;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct BindingKey {
    section: usize,
    kind: String,
    variant: String,
}

#[derive(Debug, Clone)]
struct Binding {
    rel_id: String,
    target: String,
    first_page: usize,
    last_page: usize,
}

#[derive(Debug, Clone)]
struct SectionDraft {
    pages: usize,
    headers: Vec<(String, String)>,
    footers: Vec<(String, String)>,
}

fn collect_sections(node: &XNode, pages: &mut usize, drafts: &mut Vec<SectionDraft>) {
    if node.local() == "sectPr" {
        let mut headers = Vec::new();
        let mut footers = Vec::new();
        for child in &node.children {
            match child.local() {
                "headerReference" => {
                    let variant = child.attr("type").unwrap_or("default").to_string();
                    let rel_id = child.attr_any_ns("id").unwrap_or("").to_string();
                    headers.push((variant, rel_id));
                }
                "footerReference" => {
                    let variant = child.attr("type").unwrap_or("default").to_string();
                    let rel_id = child.attr_any_ns("id").unwrap_or("").to_string();
                    footers.push((variant, rel_id));
                }
                _ => {}
            }
        }
        drafts.push(SectionDraft {
            pages: (*pages).max(1),
            headers,
            footers,
        });
        *pages = 1;
        return;
    }
    if node.local() == "br"
        && node
            .attr("type")
            .map(|value| value.eq_ignore_ascii_case("page"))
            .unwrap_or(false)
    {
        *pages += 1;
    }
    if node.local() == "lastRenderedPageBreak" {
        *pages += 1;
    }
    for child in &node.children {
        collect_sections(child, pages, drafts);
    }
}

fn normalize_variant(variant: &str) -> String {
    let trimmed = variant.trim();
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.to_ascii_lowercase()
    }
}

fn effective_bindings(pkg: &Package) -> BTreeMap<BindingKey, Binding> {
    let mut out = BTreeMap::new();
    let Some(document) = pkg.xml.get("word/document.xml") else {
        return out;
    };
    let mut drafts = Vec::new();
    let mut pages = 1usize;
    collect_sections(document, &mut pages, &mut drafts);
    let mut headers: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut footers: BTreeMap<String, (String, String)> = BTreeMap::new();
    let mut next_page = 1usize;
    for (section, draft) in drafts.iter().enumerate() {
        let first_page = next_page;
        let last_page = next_page + draft.pages.saturating_sub(1);
        next_page = last_page + 1;
        for (variant, rel_id) in &draft.headers {
            let target = pkg
                .relationship("word/document.xml", rel_id)
                .and_then(|rel| rel.resolved.clone())
                .unwrap_or_else(|| format!("<unresolved:{}>", rel_id));
            headers.insert(normalize_variant(variant), (rel_id.clone(), target));
        }
        for (variant, rel_id) in &draft.footers {
            let target = pkg
                .relationship("word/document.xml", rel_id)
                .and_then(|rel| rel.resolved.clone())
                .unwrap_or_else(|| format!("<unresolved:{}>", rel_id));
            footers.insert(normalize_variant(variant), (rel_id.clone(), target));
        }
        for (kind, map) in [("header", &headers), ("footer", &footers)] {
            for (variant, (rel_id, target)) in map {
                out.insert(
                    BindingKey {
                        section,
                        kind: kind.to_string(),
                        variant: variant.clone(),
                    },
                    Binding {
                        rel_id: rel_id.clone(),
                        target: target.clone(),
                        first_page,
                        last_page,
                    },
                );
            }
        }
    }
    out
}

pub fn compare_header_footer_bindings(
    before: &Package,
    after: &Package,
    deltas: &mut Vec<Delta>,
) -> Result<(), String> {
    if before.kind != "docx" || after.kind != "docx" {
        return Ok(());
    }
    let before_map = effective_bindings(before);
    let after_map = effective_bindings(after);
    let mut keys: Vec<BindingKey> = before_map.keys().cloned().collect();
    keys.extend(after_map.keys().cloned());
    keys.sort();
    keys.dedup();
    for key in keys {
        let left = before_map.get(&key);
        let right = after_map.get(&key);
        let (old, new) = match (left, right) {
            // Relationship IDs are package-local handles. A renumbered ID is
            // harmless when the effective section binding resolves to the
            // same part; compare the owner, type and resolved target instead.
            (Some(old), Some(new)) if old.target == new.target => {
                continue;
            }
            (Some(old), Some(new)) => (Some(old), Some(new)),
            (Some(old), None) => (Some(old), None),
            (None, Some(new)) => (None, Some(new)),
            (None, None) => continue,
        };
        let section = key.section + 1;
        let (first_page, last_page) = match new.or(old) {
            Some(binding) => (binding.first_page, binding.last_page),
            None => (0, 0),
        };
        let message = match (old, new) {
            (Some(old), Some(new)) => format!(
                "section {section} {} {} relationship changed: relationship {} targeting {} -> relationship {} targeting {} (affects every page in section {section}: pages {first_page}-{last_page})",
                key.kind, key.variant, old.rel_id, old.target, new.rel_id, new.target
            ),
            (Some(old), None) => format!(
                "section {section} {} {} binding removed: relationship {} targeting {} (affects every page in section {section}: pages {first_page}-{last_page})",
                key.kind, key.variant, old.rel_id, old.target
            ),
            (None, Some(new)) => format!(
                "section {section} {} {} binding added: relationship {} targeting {} (affects every page in section {section}: pages {first_page}-{last_page})",
                key.kind, key.variant, new.rel_id, new.target
            ),
            (None, None) => continue,
        };
        let mut delta = Delta::new(&key.kind, "word/document.xml", message);
        delta.before = old.map(|binding| binding.target.clone()).unwrap_or_default();
        delta.after = new.map(|binding| binding.target.clone()).unwrap_or_default();
        deltas.push(delta);
    }
    Ok(())
}
