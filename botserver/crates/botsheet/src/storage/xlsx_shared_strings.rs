//! Shared-string table handling for the xlsx preserve-and-passthrough (#788, E1, #4249).
//!
//! Text cells in an xlsx are normally stored as `t="s"` with an index into
//! `xl/sharedStrings.xml`. This module parses that table into a
//! `text -> index` map, appends new strings as a cell edit introduces them, and
//! rewrites the table (with its `count`/`uniqueCount` attributes).
//!
//! Keys are the **decoded** text (entities resolved), which is what the model and
//! umya both hold. The table on disk may spell the same string as `M&#234;s` or
//! `Mês`; comparing raw bytes would make every such cell look edited and append
//! a duplicate (#3265). Existing `<si>` entries are never rewritten — an append
//! only inserts the new ones and bumps the table attributes.
//!
//! SpreadsheetML may be serialized with a namespace prefix (`x:sst`, `x:si`,
//! `x:t`); elements are resolved by expanded name, and appended entries keep the
//! table's existing prefix (#4249).

use std::collections::HashMap;

use super::xlsx_xml::{is_spreadsheet_ns, xml_unescape, XmlScanner, XmlTag};

/// The shared-string table, plus the state needed to append during a merge.
pub(crate) struct SharedStrings {
    index_of: HashMap<String, usize>,
    /// Decoded text of every existing entry, in index order.
    texts: Vec<String>,
    /// Number of existing unique entries (the index the first append takes).
    pub(crate) unique: usize,
    /// New decoded strings appended during this merge, in order.
    pub(crate) appended: Vec<String>,
    /// Whether the package carries a usable `sharedStrings.xml` table. Without
    /// one there is no part to append to, so text cells stay inline strings.
    has_table: bool,
}

impl SharedStrings {
    pub(crate) fn from_xml(xml: Option<&str>) -> Self {
        let mut index_of = HashMap::new();
        let mut texts = Vec::new();
        let mut unique = 0usize;
        let usable = match xml {
            Some(xml) => collect_entries(
                xml,
                &mut index_of,
                &mut texts,
                &mut unique,
            ),
            None => false,
        };
        if !usable {
            index_of.clear();
            texts.clear();
            unique = 0;
        }
        SharedStrings {
            index_of,
            texts,
            unique,
            appended: Vec::new(),
            has_table: usable,
        }
    }

    /// True when the package has a table new strings can be appended to.
    pub(crate) fn has_table(&self) -> bool {
        self.has_table
    }

    /// The decoded text at `index`, for the dirty-cell comparison.
    pub(crate) fn text_at(&self, index: usize) -> Option<&str> {
        self.texts.get(index).map(String::as_str)
    }

    /// Returns the index for `text`, appending it when it is new. Returns
    /// `None` when there is no shared-string table to write into.
    pub(crate) fn lookup_or_append(&mut self, text: &str) -> Option<usize> {
        if !self.has_table {
            return None;
        }
        if let Some(&idx) = self.index_of.get(text) {
            return Some(idx);
        }
        // A string already appended during this merge must not be added twice.
        if let Some(idx) = self.appended.iter().position(|appended| appended == text) {
            return Some(self.unique + idx);
        }
        let idx = self.unique + self.appended.len();
        self.appended.push(text.to_string());
        Some(idx)
    }
}

/// Reads every `<si>` entry in a namespace-aware way. Returns `false` when the
/// part is not a complete `<sst>...</sst>` table; the caller then treats the
/// table as absent instead of failing the save (#3265).
fn collect_entries(
    xml: &str,
    index_of: &mut HashMap<String, usize>,
    texts: &mut Vec<String>,
    unique: &mut usize,
) -> bool {
    let mut scanner = XmlScanner::new(xml);
    let mut in_sst = false;
    let mut saw_sst_close = false;
    let mut in_si = false;
    let mut si_text = String::new();
    let mut pending_t: Option<usize> = None;
    let mut phonetic_depth = 0usize;
    loop {
        let tag = match scanner.next_tag() {
            Ok(Some(tag)) => tag,
            Ok(None) | Err(_) => break,
        };
        if !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.local == "sst" {
            if !tag.closing && !tag.self_closing {
                in_sst = true;
            } else if tag.closing && in_sst {
                saw_sst_close = true;
            }
            continue;
        }
        if !in_sst {
            continue;
        }
        // Phonetic runs (`<rPh>`) are not part of the cell text the model
        // keeps; their `<t>` children must not leak into the comparison.
        if tag.local == "rPh" {
            if tag.closing {
                phonetic_depth = phonetic_depth.saturating_sub(1);
            } else if !tag.self_closing {
                phonetic_depth += 1;
            }
            continue;
        }
        if phonetic_depth > 0 {
            continue;
        }
        if tag.local == "si" {
            if tag.closing {
                if in_si {
                    push_entry(&si_text, index_of, texts, unique);
                    in_si = false;
                    si_text.clear();
                    pending_t = None;
                }
            } else if tag.self_closing {
                push_entry("", index_of, texts, unique);
            } else {
                in_si = true;
                si_text.clear();
                pending_t = None;
            }
            continue;
        }
        if !in_si || tag.local != "t" {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending_t.take() {
                if start <= tag.start {
                    si_text.push_str(&xml[start..tag.start]);
                }
            }
        } else if tag.self_closing {
            pending_t = None;
        } else {
            pending_t = Some(tag.end);
        }
    }
    saw_sst_close
}

fn push_entry(
    raw_text: &str,
    index_of: &mut HashMap<String, usize>,
    texts: &mut Vec<String>,
    unique: &mut usize,
) {
    let text = xml_unescape(raw_text);
    index_of.entry(text.clone()).or_insert(*unique);
    texts.push(text);
    *unique += 1;
}

/// Appends new `<si>` entries to `xl/sharedStrings.xml` and bumps the
/// `uniqueCount`/`count` attributes. `count` is a preallocation hint (Excel and
/// LibreOffice recompute it), so it is bumped by the append count rather than
/// reconciled per-cell; `uniqueCount` is exact. Every existing `<si>` keeps its
/// exact bytes: new entries are inserted just before `</sst>`.
pub(crate) fn rewrite_shared_strings(
    xml: &str,
    appended: &[String],
    old_unique: usize,
) -> Result<String, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut open: Option<XmlTag> = None;
    let mut close_start: Option<usize> = None;
    loop {
        let tag = match scanner.next_tag() {
            Ok(Some(tag)) => tag,
            Ok(None) => break,
            Err(reason) => return Err(reason),
        };
        if !is_spreadsheet_ns(tag.ns.as_deref()) || tag.local != "sst" {
            continue;
        }
        if !tag.closing && open.is_none() {
            open = Some(tag);
        } else if tag.closing && open.is_some() {
            close_start = Some(tag.start);
            break;
        }
    }
    let open = open.ok_or_else(|| "missing <sst>".to_string())?;
    let close = close_start.ok_or_else(|| "missing </sst>".to_string())?;

    let si = qualified(&open.prefix, "si");
    let t = qualified(&open.prefix, "t");
    let mut new_si = String::new();
    for text in appended {
        new_si.push_str(&format!(
            r#"<{si}><{t} xml:space="preserve">{}</{t}></{si}>"#,
            super::xlsx_cell_emit::xml_escape(text)
        ));
    }

    let new_unique = old_unique + appended.len();
    let mut edits: Vec<(usize, usize, String)> = vec![(close, close, new_si)];
    let mut has_unique = false;
    let mut has_count = false;
    for attr in &open.attrs {
        if attr.ns.is_some() {
            continue;
        }
        if attr.local == "uniqueCount" {
            has_unique = true;
            edits.push((
                attr.value_start,
                attr.value_end,
                new_unique.to_string(),
            ));
        } else if attr.local == "count" {
            has_count = true;
            let base = attr.value.parse::<usize>().unwrap_or(0);
            edits.push((
                attr.value_start,
                attr.value_end,
                (base + appended.len()).to_string(),
            ));
        }
    }
    let mut missing = String::new();
    if !has_unique {
        missing.push_str(&format!(r#" uniqueCount="{new_unique}""#));
    }
    if !has_count {
        missing.push_str(&format!(r#" count="{}""#, appended.len()));
    }
    if !missing.is_empty() {
        let insert = if open.self_closing {
            open.end.saturating_sub(2)
        } else {
            open.end.saturating_sub(1)
        };
        edits.push((insert, insert, missing));
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = xml.to_string();
    for (start, end, replacement) in edits {
        if start > end || end > out.len() {
            return Err("sharedStrings.xml rewrite produced an invalid range".to_string());
        }
        out.replace_range(start..end, &replacement);
    }
    Ok(out)
}

fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    }
}

