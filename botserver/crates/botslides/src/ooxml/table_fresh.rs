//! Fresh cell rendering for merged-row insertion (#4846).
//!
//! Clones an ordinary template cell's fill, borders and paragraph/run
//! properties while clearing old text, identifiers, hyperlinks and any merge
//! attributes inherited from the template.

use super::paragraphs::render_paragraph;
use super::scan::{escape_xml, find_open};

/// Clones a cell from an ordinary template row, keeping its fill, borders and
/// paragraph/run properties while clearing old text, IDs and merge attributes
/// (#4846). No user-visible content is carried over.
pub(super) fn render_fresh_cell(slice: &str, text: &str) -> Result<String, String> {
    let open_end = slice
        .find('>')
        .ok_or_else(|| "a template cell has an unterminated a:tc".to_string())?;
    let close_start = slice
        .len()
        .checked_sub("</a:tc>".len())
        .ok_or_else(|| "a template cell is truncated".to_string())?;
    if close_start <= open_end || !slice.ends_with("</a:tc>") {
        return Err("a template cell does not close with </a:tc>".to_string());
    }
    let open = slice
        .get(..=open_end)
        .ok_or_else(|| "a template cell tag is outside the slice".to_string())?;
    let body = slice
        .get(open_end + 1..close_start)
        .ok_or_else(|| "a template cell body is outside the slice".to_string())?;
    let clean_open = strip_fresh_attributes(open);
    let clean_body = strip_fresh_attributes(body);
    let clean_body = strip_hyperlink_elements(&clean_body);
    let fresh_paragraph = fresh_paragraph(&clean_body, text);
    let mut rewritten = String::new();
    let mut cursor = 0usize;
    let mut inserted = false;
    while let Some(relative) = find_open(&clean_body, cursor, "<a:p") {
        let start = cursor + relative;
        rewritten.push_str(&clean_body[cursor..start]);
        let rest = &clean_body[start..];
        let tag_end = rest
            .find('>')
            .map(|offset| start + offset + 1)
            .ok_or_else(|| "a template cell paragraph is unterminated".to_string())?;
        let self_closing = clean_body
            .get(start..tag_end)
            .map(|tag| tag.trim_end().ends_with("/>"))
            .unwrap_or(false);
        let end = if self_closing {
            tag_end
        } else {
            clean_body[tag_end..]
                .find("</a:p>")
                .map(|offset| tag_end + offset + "</a:p>".len())
                .unwrap_or(clean_body.len())
        };
        if !inserted {
            rewritten.push_str(&fresh_paragraph);
            inserted = true;
        }
        cursor = end;
    }
    rewritten.push_str(&clean_body[cursor..]);
    if !inserted {
        if let Some(position) = rewritten.find("</a:txBody>") {
            rewritten.insert_str(position, &fresh_paragraph);
        } else if let Some(position) = rewritten.find("<a:tcPr") {
            let tx_body = format!(
                "<a:txBody><a:bodyPr/><a:lstStyle/>{fresh_paragraph}</a:txBody>"
            );
            rewritten.insert_str(position, &tx_body);
        } else {
            let tx_body = format!(
                "<a:txBody><a:bodyPr/><a:lstStyle/>{fresh_paragraph}</a:txBody>"
            );
            rewritten.push_str(&tx_body);
        }
    }
    Ok(format!("{clean_open}{rewritten}</a:tc>"))
}

/// Builds one paragraph with the template's paragraph/run properties and the
/// requested single-line text, falling back to a bare run when the template
/// has no paragraph to clone.
fn fresh_paragraph(body: &str, text: &str) -> String {
    if let Some(relative) = find_open(body, 0, "<a:p") {
        let rest = &body[relative..];
        if let Some(tag_end) = rest.find('>') {
            let tag = &rest[..=tag_end];
            if tag.trim_end().ends_with("/>") {
                let open = tag.trim_end().trim_end_matches('/').trim_end();
                return format!(
                    "{open}><a:r><a:t>{}</a:t></a:r></a:p>",
                    escape_xml(text)
                );
            }
            if let Some(close) = rest.find("</a:p>") {
                let template = &rest[..close + "</a:p>".len()];
                if let Some(rendered) = render_paragraph(template, text) {
                    return rendered;
                }
            }
        }
    }
    format!(
        "<a:p><a:r><a:t>{}</a:t></a:r></a:p>",
        escape_xml(text)
    )
}

fn strip_hyperlink_elements(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut cursor = 0usize;
    while cursor < body.len() {
        let next_click = find_open(body, cursor, "<a:hlinkClick");
        let next_over = find_open(body, cursor, "<a:hlinkMouseOver");
        let next = match (next_click, next_over) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some(start) = next else {
            out.push_str(&body[cursor..]);
            break;
        };
        out.push_str(&body[cursor..start]);
        let Some(tag_end_rel) = body[start..].find('>') else {
            break;
        };
        let tag_end = start + tag_end_rel + 1;
        let tag = &body[start..tag_end];
        if tag.trim_end().ends_with("/>") {
            cursor = tag_end;
            continue;
        }
        let close = if tag.starts_with("<a:hlinkClick") {
            "</a:hlinkClick>"
        } else {
            "</a:hlinkMouseOver>"
        };
        cursor = body[tag_end..]
            .find(close)
            .map(|offset| tag_end + offset + close.len())
            .unwrap_or(body.len());
    }
    out
}

/// Strips merge attributes and identifiers from every opening tag while
/// leaving all other XML byte-identical.
fn strip_fresh_attributes(xml: &str) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut cursor = 0usize;
    while let Some(relative) = xml[cursor..].find('<') {
        let start = cursor + relative;
        out.push_str(&xml[cursor..start]);
        let Some(end_relative) = xml[start..].find('>') else {
            out.push_str(&xml[start..]);
            return out;
        };
        let end = start + end_relative;
        let tag = &xml[start..=end];
        if tag.starts_with("</") || tag.starts_with("<?") || tag.starts_with("<!") {
            out.push_str(tag);
        } else {
            out.push_str(&strip_tag_attributes(tag));
        }
        cursor = end + 1;
    }
    out.push_str(&xml[cursor..]);
    out
}

fn stripped_attribute(name: &str) -> bool {
    matches!(name, "gridSpan" | "rowSpan" | "hMerge" | "vMerge" | "id" | "r:id")
        || name.ends_with(":id")
        || name.ends_with("Id")
}

fn strip_tag_attributes(tag: &str) -> String {
    let bytes = tag.as_bytes();
    let mut out = String::with_capacity(tag.len());
    let mut index = 1usize;
    let name_start = index;
    while index < bytes.len()
        && !bytes[index].is_ascii_whitespace()
        && bytes[index] != b'/'
        && bytes[index] != b'>'
    {
        index += 1;
    }
    if let Some(name) = tag.get(name_start..index) {
        out.push('<');
        out.push_str(name);
    }
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'>' || byte == b'/' {
            if let Some(rest) = tag.get(index..) {
                out.push_str(rest);
            }
            break;
        }
        if byte.is_ascii_whitespace() {
            if let Some(rest) = tag.get(index..=index) {
                out.push_str(rest);
            }
            index += 1;
            continue;
        }
        let attr_start = index;
        while index < bytes.len()
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'='
            && bytes[index] != b'/'
            && bytes[index] != b'>'
        {
            index += 1;
        }
        if index == attr_start {
            if let Some(ch) = tag.get(index..).and_then(|rest| rest.chars().next()) {
                out.push(ch);
                index += ch.len_utf8();
            } else {
                break;
            }
            continue;
        }
        let name = tag.get(attr_start..index).unwrap_or("");
        let mut attr_end = index;
        while attr_end < bytes.len() && bytes[attr_end].is_ascii_whitespace() {
            attr_end += 1;
        }
        if attr_end < bytes.len() && bytes[attr_end] == b'=' {
            attr_end += 1;
            while attr_end < bytes.len() && bytes[attr_end].is_ascii_whitespace() {
                attr_end += 1;
            }
            if attr_end < bytes.len()
                && (bytes[attr_end] == b'"' || bytes[attr_end] == b'\'')
            {
                let quote = bytes[attr_end];
                attr_end += 1;
                while attr_end < bytes.len() && bytes[attr_end] != quote {
                    attr_end += 1;
                }
                if attr_end < bytes.len() {
                    attr_end += 1;
                }
            } else {
                while attr_end < bytes.len()
                    && !bytes[attr_end].is_ascii_whitespace()
                    && bytes[attr_end] != b'>'
                    && bytes[attr_end] != b'/'
                {
                    attr_end += 1;
                }
            }
        } else {
            attr_end = index;
        }
        if !stripped_attribute(name) {
            if let Some(raw) = tag.get(attr_start..attr_end) {
                out.push_str(raw);
            }
        }
        index = attr_end.max(index);
    }
    out
}
