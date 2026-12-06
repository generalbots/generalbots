//! Shared-string table handling for the xlsx preserve-and-passthrough (#788, E1).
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

use std::collections::HashMap;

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
        // A table without its closing tag cannot be appended to; treat it as
        // absent so text cells fall back to inline strings instead of making
        // the save fail later (#3265).
        let usable = xml.is_some_and(|xml| xml.contains("<sst") && xml.contains("</sst>"));
        if let Some(xml) = xml.filter(|_| usable) {
            // Phonetic runs (`<rPh>`) are not part of the cell text the model
            // keeps; their `<t>` children must not leak into the comparison.
            let xml = strip_phonetic_runs(xml);
            let si_re = crate::re_cache::cached_re!(r"(?s)<si>(.*?)</si>");
            let t_re = crate::re_cache::cached_re!(r"(?s)<t(?: [^>]*)?>(.*?)</t>");
            if let Some(si_re) = si_re {
                for si in si_re.captures_iter(&xml) {
                    let mut text = String::new();
                    if let (Some(body), Some(t_re)) = (si.get(1), t_re) {
                        for t in t_re.captures_iter(body.as_str()) {
                            if let Some(m) = t.get(1) {
                                text.push_str(m.as_str());
                            }
                        }
                    }
                    let text = super::xlsx_cell_emit::xml_unescape(&text);
                    index_of.entry(text.clone()).or_insert(unique);
                    texts.push(text);
                    unique += 1;
                }
            }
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

/// Removes `<rPh …>…</rPh>` (and self-closing) blocks from a table.
fn strip_phonetic_runs(xml: &str) -> String {
    let Some(re) = crate::re_cache::cached_re!(r"(?s)<rPh\b[^>]*/>|<rPh\b[^>]*>.*?</rPh>") else {
        return xml.to_string();
    };
    re.replace_all(xml, "").to_string()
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
    let close = xml.rfind("</sst>").ok_or("missing </sst>")?;

    let mut new_si = String::new();
    for text in appended {
        new_si.push_str(&format!(
            r#"<si><t xml:space="preserve">{}</t></si>"#,
            super::xlsx_cell_emit::xml_escape(text)
        ));
    }

    let mut out = String::with_capacity(xml.len() + new_si.len());
    out.push_str(&xml[..close]);
    out.push_str(&new_si);
    out.push_str(&xml[close..]);

    let new_unique = old_unique + appended.len();
    out = bump_int_attr(&out, "uniqueCount", new_unique);
    out = bump_int_attr_add(&out, "count", appended.len());
    Ok(out)
}

/// Replaces `attr="N"` with the given value, or inserts the attribute after the
/// opening `<sst` tag when it is absent.
fn bump_int_attr(xml: &str, attr: &str, value: usize) -> String {
    let pattern = format!(r#"\b{attr}="(\d+)""#);
    let Some(re) = crate::re_cache::dynamic(&pattern) else {
        return xml.to_string();
    };
    if re.is_match(xml) {
        re.replace(xml, format!(r#"{attr}="{value}""#)).to_string()
    } else {
        xml.replacen("<sst", &format!(r#"<sst {attr}="{value}""#), 1)
    }
}

/// Like [`bump_int_attr`] but ADDS `delta` to the existing value (used for
/// `count`, whose base is read from the original document).
fn bump_int_attr_add(xml: &str, attr: &str, delta: usize) -> String {
    let pattern = format!(r#"\b{attr}="(\d+)""#);
    let Some(re) = crate::re_cache::dynamic(&pattern) else {
        return xml.to_string();
    };
    if re.is_match(xml) {
        re.replace(xml, |caps: &regex::Captures| {
            let base: usize = caps[1].parse().unwrap_or(0);
            format!(r#"{attr}="{}""#, base + delta)
        })
        .to_string()
    } else {
        xml.replacen("<sst", &format!(r#"<sst {attr}="{delta}""#), 1)
    }
}
