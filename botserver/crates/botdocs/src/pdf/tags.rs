//! Raw HTML tag helpers used while recovering the block model.

use crate::storage_core::decode_html_entities;

/// Lower-cased tag name of a raw tag body (`h1 id="x"` → `h1`).
pub(crate) fn tag_name(tag: &str) -> String {
    tag.split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

/// Reads `name="value"` (or `name='value'`) from a raw tag body.
///
/// Used for `id=` (heading destinations), `href=#...` (TOC links), `src=` and
/// `alt=` (images).
pub(crate) fn attribute_value(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{name}=");
    let mut search_from = 0;
    while let Some(offset) = lower[search_from..].find(&needle) {
        let absolute = search_from + offset;
        // `data-id=` must not satisfy a lookup for `id=`.
        let glued_to_other_name = absolute > 0
            && lower[..absolute]
                .chars()
                .next_back()
                .is_some_and(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_');
        if glued_to_other_name {
            search_from = absolute + needle.len();
            continue;
        }
        let rest = tag[absolute + needle.len()..].trim_start();
        let value = match rest.chars().next() {
            Some(quote @ ('"' | '\'')) => rest[1..].split(quote).next().unwrap_or(""),
            _ => rest
                .split(|ch: char| ch.is_whitespace() || ch == '>')
                .next()
                .unwrap_or(""),
        };
        return Some(decode_html_entities(value).trim().to_string());
    }
    None
}

/// `class="gb-doc-page-break"` (DOCX converter) and `class="gb-page-break"`
/// (Ctrl+Enter in the editor) both mean "start a new page".
pub(crate) fn is_page_break(tag: &str) -> bool {
    let lower = tag.to_ascii_lowercase();
    let name = tag_name(tag);
    matches!(name.as_str(), "div" | "hr" | "p") && lower.contains("page-break")
}

/// `colspan`/`rowspan` value clamped to a sane positive span.
pub(crate) fn parse_span(tag: &str, name: &str) -> usize {
    attribute_value(tag, name)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .clamp(1, 64)
}

/// `<ol start="3">` continues numbering from three.
pub(crate) fn parse_start(tag: &str) -> usize {
    let lower = tag.to_ascii_lowercase();
    let Some(position) = lower.find("start=") else {
        return 1;
    };
    let rest = &lower[position + "start=".len()..];
    let digits: String = rest
        .trim_start_matches(['"', '\''])
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    digits.parse::<usize>().unwrap_or(1).max(1)
}

/// Embedded objects the text pipeline cannot represent.
///
/// They are refused by a strict export (415 Unsupported Media Type) and shown
/// as a visible placeholder by the default lenient one, so content is never
/// dropped silently.
pub(crate) fn is_unsupported_embed(name: &str) -> bool {
    matches!(
        name,
        "object" | "embed" | "iframe" | "video" | "audio" | "canvas"
    )
}

/// Trims the outer whitespace of the run list and drops empty runs.
pub(crate) fn trim_runs(runs: &mut Vec<super::blocks::InlineRun>) {
    if let Some(first) = runs.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = runs.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    runs.retain(|run| !run.text.trim().is_empty());
}
