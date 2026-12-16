//! Lightweight XML scanning helpers for DOCX table parts.

use crate::math_omml_scan::{next_tag, Tag};

/// Finds the closing tag matching the open element that ends at `from`.
pub(crate) fn matching_close<'a>(xml: &'a str, from: usize, local: &str) -> Option<Tag<'a>> {
    let mut depth = 1usize;
    let mut pos = from;
    while let Some(tag) = next_tag(xml, pos) {
        if tag.local == local {
            if tag.closing {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(tag);
                }
            } else if tag.opening {
                depth += 1;
            }
        }
        pos = tag.end;
    }
    None
}

/// Inner XML of an element and the byte offset just after its closing tag.
pub(crate) fn element_inner<'a>(xml: &'a str, tag: &Tag<'_>) -> Option<(&'a str, usize)> {
    if tag.closing {
        return None;
    }
    if tag.self_closing {
        return Some(("", tag.end));
    }
    let close = matching_close(xml, tag.end, tag.local)?;
    Some((&xml[tag.end..close.start], close.end))
}

/// Attributes of one start tag, with namespace prefixes stripped and XML
/// entities decoded. Boolean attributes (no `=`) get an empty value.
pub(crate) fn attributes(body: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'/' {
        pos += 1;
    }
    while pos < bytes.len() {
        while pos < bytes.len() && (bytes[pos].is_ascii_whitespace() || bytes[pos] == b'/') {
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
        if pos == name_start {
            pos += 1;
            continue;
        }
        let raw_name = &body[name_start..pos];
        let is_namespace_or_xml = raw_name == "xmlns"
            || raw_name.starts_with("xmlns:")
            || raw_name.starts_with("xml:");
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let local = match raw_name.rsplit_once(':') {
            Some((_, local)) => local,
            None => raw_name,
        };
        if pos < bytes.len() && bytes[pos] == b'=' {
            pos += 1;
            while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if pos < bytes.len() && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                let quote = bytes[pos];
                pos += 1;
                let value_start = pos;
                while pos < bytes.len() && bytes[pos] != quote {
                    pos += 1;
                }
                let raw_value = &body[value_start..pos];
                if pos < bytes.len() {
                    pos += 1;
                }
                let value = quick_xml::escape::unescape(raw_value)
                    .map(|decoded| decoded.into_owned())
                    .unwrap_or_else(|_| raw_value.to_string());
                if !is_namespace_or_xml {
                    out.push((local.to_string(), value));
                }
                continue;
            }
        }
        if !is_namespace_or_xml {
            out.push((local.to_string(), String::new()));
        }
    }
    out
}

pub(crate) fn attr(body: &str, local: &str) -> Option<String> {
    attributes(body)
        .into_iter()
        .find(|(name, _)| name == local)
        .map(|(_, value)| value)
}

pub(crate) fn attr_from(attributes: &[(String, String)], local: &str) -> Option<String> {
    attributes
        .iter()
        .find(|(name, _)| name == local)
        .map(|(_, value)| value.clone())
}

pub(crate) fn attr_u32(body: &str, local: &str) -> Option<u32> {
    attr(body, local)?.trim().parse::<u32>().ok()
}

pub(crate) fn attr_i32(body: &str, local: &str) -> Option<i32> {
    attr(body, local)?.trim().parse::<i32>().ok()
}

/// Whether a Word boolean property element / value is switched on.
pub(crate) fn on_value(value: Option<&str>) -> bool {
    match value.map(str::trim) {
        None | Some("") => true,
        Some(raw) => !matches!(raw.to_ascii_lowercase().as_str(), "0" | "false" | "off" | "none"),
    }
}

/// Text content of a simple element, XML-unescaped.
pub(crate) fn text_content(inner: &str) -> String {
    let raw = inner.trim();
    quick_xml::escape::unescape(raw)
        .map(|decoded| decoded.into_owned())
        .unwrap_or_else(|_| raw.to_string())
}
