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

#[derive(Clone)]
enum RichKind {
    None,
    SingleRun(String),
    Unsupported,
}

pub(crate) enum AppendedString {
    Plain(String),
    Rich { text: String, run_props: String },
}

/// The shared-string table, plus the state needed to append during a merge.
pub(crate) struct SharedStrings {
    index_of: HashMap<String, usize>,
    /// Decoded text of every existing entry, in index order.
    texts: Vec<String>,
    /// Number of existing unique entries (the index the first append takes).
    pub(crate) unique: usize,
    /// New strings appended during this merge, in order.
    pub(crate) appended: Vec<AppendedString>,
    /// Phonetic-run flag per existing entry, in index order.
    phonetic: Vec<bool>,
    /// Rich-text shape per existing entry, in index order.
    rich: Vec<RichKind>,
    /// Whether the package carries a usable `sharedStrings.xml` table. Without
    /// one there is no part to append to, so text cells stay inline strings.
    has_table: bool,
}

impl SharedStrings {
    pub(crate) fn from_xml(xml: Option<&str>) -> Self {
        let mut index_of = HashMap::new();
        let mut texts = Vec::new();
        let mut phonetic = Vec::new();
        let mut rich: Vec<RichKind> = Vec::new();
        let mut unique = 0usize;
        let usable = match xml {
            Some(xml) => collect_entries(
                xml,
                &mut index_of,
                &mut texts,
                &mut phonetic,
                &mut rich,
                &mut unique,
            ),
            None => false,
        };
        if !usable {
            index_of.clear();
            texts.clear();
            phonetic.clear();
            rich.clear();
            unique = 0;
        }
        SharedStrings {
            index_of,
            texts,
            unique,
            appended: Vec::new(),
            phonetic,
            rich,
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

    /// True when `index` addresses an existing table entry.
    pub(crate) fn is_valid_index(&self, index: usize) -> bool {
        index < self.texts.len()
    }

    /// True when the existing entry at `index` carries phonetic runs (`<rPh>`)
    /// the model cannot rewrite without dropping them.
    pub(crate) fn has_phonetic_at(&self, index: usize) -> bool {
        self.phonetic.get(index).copied().unwrap_or(false)
    }

    /// True when `index` carries rich-text runs (`<r>`) a plain edit would flatten.
    pub(crate) fn has_rich_text_at(&self, index: usize) -> bool {
        matches!(
            self.rich.get(index),
            Some(RichKind::SingleRun(_)) | Some(RichKind::Unsupported)
        )
    }

    /// True when the rich entry at `index` has one run safe to copy with new text.
    pub(crate) fn is_single_run_rich_at(&self, index: usize) -> bool {
        matches!(self.rich.get(index), Some(RichKind::SingleRun(_)))
    }

    /// Appends a copy of the single-run rich entry at `index` with new text.
    pub(crate) fn lookup_or_append_rich(&mut self, index: usize, text: &str) -> Option<usize> {
        if !self.has_table {
            return None;
        }
        let RichKind::SingleRun(props) = self.rich.get(index)?.clone() else {
            return None;
        };
        if let Some(pos) = self.appended.iter().position(|entry| match entry {
            AppendedString::Rich { text: existing, run_props } => existing == text && *run_props == props,
            AppendedString::Plain(_) => false,
        }) {
            return Some(self.unique + pos);
        }
        let idx = self.unique + self.appended.len();
        self.appended.push(AppendedString::Rich {
            text: text.to_string(),
            run_props: props,
        });
        Some(idx)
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
        if let Some(idx) = self.appended.iter().position(|entry| {
            matches!(entry, AppendedString::Plain(name) if name == text)
        }) {
            return Some(self.unique + idx);
        }
        let idx = self.unique + self.appended.len();
        self.appended.push(AppendedString::Plain(text.to_string()));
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
    phonetic: &mut Vec<bool>,
    rich: &mut Vec<RichKind>,
    unique: &mut usize,
) -> bool {
    let mut scanner = XmlScanner::new(xml);
    let mut in_sst = false;
    let mut saw_sst_close = false;
    let mut in_si = false;
    let mut si_text = String::new();
    let mut si_phonetic = false;
    let mut si_runs = 0usize;
    let mut si_in_run = false;
    let mut si_run_props: Option<String> = None;
    let mut si_rpr_open: Option<usize> = None;
    let mut si_rpr_count = 0usize;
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
        // keeps; their `<t>` children must not leak into the comparison, and an
        // edited cell referencing such an entry is refused instead of flattening.
        if tag.local == "rPh" {
            if tag.closing {
                phonetic_depth = phonetic_depth.saturating_sub(1);
            } else if !tag.self_closing {
                phonetic_depth += 1;
            }
            if in_si {
                si_phonetic = true;
            }
            continue;
        }
        if phonetic_depth > 0 {
            continue;
        }
        if tag.local == "si" {
            if tag.closing {
                if in_si {
                    let kind = if si_runs == 0 {
                        RichKind::None
                    } else if si_runs == 1 && si_rpr_count <= 1 && si_rpr_open.is_none() {
                        RichKind::SingleRun(si_run_props.take().unwrap_or_default())
                    } else {
                        RichKind::Unsupported
                    };
                    push_entry(&si_text, si_phonetic, kind, index_of, texts, phonetic, rich, unique);
                    in_si = false;
                    si_text.clear();
                    si_phonetic = false;
                    si_runs = 0;
                    si_in_run = false;
                    si_run_props = None;
                    si_rpr_open = None;
                    si_rpr_count = 0;
                    pending_t = None;
                }
            } else if tag.self_closing {
                push_entry("", false, RichKind::None, index_of, texts, phonetic, rich, unique);
            } else {
                in_si = true;
                si_text.clear();
                si_phonetic = false;
                si_runs = 0;
                si_in_run = false;
                si_run_props = None;
                si_rpr_open = None;
                si_rpr_count = 0;
                pending_t = None;
            }
            continue;
        }
        if in_si && tag.local == "r" {
            if tag.closing {
                si_in_run = false;
            } else {
                si_runs += 1;
                si_in_run = !tag.self_closing;
            }
            continue;
        }
        if in_si && si_in_run && tag.local == "rPr" {
            if tag.closing {
                if let Some(start) = si_rpr_open.take() {
                    if si_runs == 1 && si_rpr_count == 1 && start <= tag.end {
                        si_run_props = Some(xml[start..tag.end].to_string());
                    }
                }
            } else {
                si_rpr_count += 1;
                if tag.self_closing {
                    if si_runs == 1 && si_rpr_count == 1 {
                        si_run_props = Some(xml[tag.start..tag.end].to_string());
                    }
                } else {
                    si_rpr_open = Some(tag.start);
                }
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
    has_phonetic: bool,
    rich: RichKind,
    index_of: &mut HashMap<String, usize>,
    texts: &mut Vec<String>,
    phonetic: &mut Vec<bool>,
    rich_entries: &mut Vec<RichKind>,
    unique: &mut usize,
) {
    let text = xml_unescape(raw_text);
    index_of.entry(text.clone()).or_insert(*unique);
    texts.push(text);
    phonetic.push(has_phonetic);
    rich_entries.push(rich);
    *unique += 1;
}

/// Counts `<c t="s">` cells in one worksheet part. Used to reconcile the
/// `sst/@count` attribute against the actual references after a patch.
pub(crate) fn count_shared_references(xml: &str) -> Result<usize, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut count = 0usize;
    while let Some(tag) = scanner.next_tag()? {
        if tag.closing || tag.local != "c" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if super::xlsx_xml::plain_attr(&tag, "t") == Some("s") {
            count += 1;
        }
    }
    Ok(count)
}

/// Appends new `<si>` entries to `xl/sharedStrings.xml` and reconciles the
/// `uniqueCount`/`count` attributes. `uniqueCount` is the exact number of
/// entries; `count` is the total number of shared-string cell references in
/// the saved worksheets, so it no longer drifts when an edit moves a cell from
/// an old entry to a new one. Every existing `<si>` keeps its exact bytes: new
/// entries are inserted just before `</sst>`.
pub(crate) fn rewrite_shared_strings(
    xml: &str,
    appended: &[AppendedString],
    old_unique: usize,
    reference_count: usize,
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
    let r = qualified(&open.prefix, "r");
    let t = qualified(&open.prefix, "t");
    let mut new_si = String::new();
    for entry in appended {
        match entry {
            AppendedString::Plain(text) => new_si.push_str(&format!(
                r#"<{si}><{t} xml:space="preserve">{}</{t}></{si}>"#,
                super::xlsx_cell_emit::xml_escape(text)
            )),
            AppendedString::Rich { text, run_props } => new_si.push_str(&format!(
                r#"<{si}><{r}>{run_props}<{t} xml:space="preserve">{}</{t}></{r}></{si}>"#,
                super::xlsx_cell_emit::xml_escape(text)
            )),
        }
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
            edits.push((
                attr.value_start,
                attr.value_end,
                reference_count.to_string(),
            ));
        }
    }
    let mut missing = String::new();
    if !has_unique {
        missing.push_str(&format!(r#" uniqueCount="{new_unique}""#));
    }
    if !has_count {
        missing.push_str(&format!(r#" count="{reference_count}""#));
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

