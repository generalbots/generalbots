//! Character-style resolution for DOCX fidelity patches (#4682 / D04).
//!
//! The editor needs to tell three bold states apart: an absent `<w:b>` that
//! inherits from a paragraph/character style, an explicit `<w:b/>` and an
//! explicit `<w:b w:val="0"/>`. This module reads `word/styles.xml` into a
//! small, read-only inheritance table so the source parser can report the
//! effective bold state without rewriting shared styles.

use std::collections::{BTreeMap, BTreeSet};

use crate::docx_fidelity::fields::ToggleState;
use crate::math_omml_scan::{next_tag, tag_attr};

#[derive(Debug, Clone, Default)]
struct StyleEntry {
    based_on: Option<String>,
    bold: ToggleState,
}

/// Effective bold inheritance from `word/styles.xml`.
#[derive(Debug, Clone, Default)]
pub struct StyleTable {
    default_bold: ToggleState,
    styles: BTreeMap<String, StyleEntry>,
}

impl StyleTable {
    /// Parses `word/styles.xml` without touching or normalizing its bytes.
    pub fn from_xml(styles_xml: &str) -> Self {
        let mut table = StyleTable::default();
        let mut doc_defaults = 0usize;
        let mut current_id: Option<String> = None;
        let mut current_entry = StyleEntry::default();
        let mut style_depth = 0usize;
        let mut pos = 0usize;
        while let Some(tag) = next_tag(styles_xml, pos) {
            pos = tag.end;
            let local = tag.local;
            if local == "docDefaults" {
                if tag.closing {
                    doc_defaults = doc_defaults.saturating_sub(1);
                } else if !tag.self_closing {
                    doc_defaults += 1;
                }
                continue;
            }
            if current_id.is_some() {
                if local == "style" {
                    if tag.closing {
                        style_depth = style_depth.saturating_sub(1);
                        if style_depth == 0 {
                            let id = current_id.take().unwrap_or_default();
                            let entry = std::mem::take(&mut current_entry);
                            if !id.is_empty() {
                                table.styles.insert(id, entry);
                            }
                        }
                    } else if !tag.self_closing {
                        style_depth += 1;
                    }
                    continue;
                }
                if style_depth == 1 {
                    if local == "basedOn" && !tag.closing {
                        current_entry.based_on =
                            tag_attr(tag.body, "w:val").map(str::to_string);
                    } else if local == "b" && !tag.closing {
                        current_entry.bold = ToggleState::from_tag_body(tag.body);
                    }
                }
                continue;
            }
            if local == "style" && !tag.closing {
                let id = tag_attr(tag.body, "w:styleId")
                    .or_else(|| tag_attr(tag.body, "styleId"))
                    .unwrap_or_default()
                    .to_string();
                if tag.self_closing {
                    if !id.is_empty() {
                        table.styles.insert(id, StyleEntry::default());
                    }
                } else {
                    current_id = Some(id);
                    current_entry = StyleEntry::default();
                    style_depth = 1;
                }
                continue;
            }
            if doc_defaults > 0 && local == "b" && !tag.closing {
                table.default_bold = ToggleState::from_tag_body(tag.body);
            }
        }
        if let Some(id) = current_id.take() {
            if !id.is_empty() {
                table.styles.insert(id, current_entry);
            }
        }
        table
    }

    fn style_chain(&self, style_id: &str) -> Vec<&StyleEntry> {
        let mut chain: Vec<&StyleEntry> = Vec::new();
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut cursor = Some(style_id);
        while let Some(id) = cursor {
            if !seen.insert(id) {
                break;
            }
            let Some(entry) = self.styles.get(id) else {
                break;
            };
            chain.push(entry);
            cursor = entry.based_on.as_deref();
        }
        chain.reverse();
        chain
    }

    /// Resolves one named style's bold state, applying `basedOn` from root to leaf.
    pub fn style_bold(&self, style_id: &str) -> Option<bool> {
        if !self.styles.contains_key(style_id) {
            return None;
        }
        let mut value: Option<bool> = match self.default_bold {
            ToggleState::Missing => None,
            ToggleState::On => Some(true),
            ToggleState::Off => Some(false),
        };
        for entry in self.style_chain(style_id) {
            match entry.bold {
                ToggleState::Missing => {}
                ToggleState::On => value = Some(true),
                ToggleState::Off => value = Some(false),
            }
        }
        Some(value.unwrap_or(false))
    }

    /// Effective bold state for a run before its direct `<w:b>` override:
    /// document defaults, paragraph style chain, then character style chain.
    pub fn resolve_bold(&self, paragraph_style: Option<&str>, run_style: Option<&str>) -> bool {
        let mut value = matches!(self.default_bold, ToggleState::On);
        if let Some(style_id) = paragraph_style.and_then(|id| self.style_bold(id)) {
            value = style_id;
        }
        if let Some(style_id) = run_style.and_then(|id| self.style_bold(id)) {
            value = style_id;
        }
        value
    }
}

#[cfg(test)]
#[path = "../docx_fidelity_style_tests.rs"]
mod tests;
