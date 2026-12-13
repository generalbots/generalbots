//! Restricted vector source for a mail signature (#3484).
//!
//! An editor may start from a vector document, but only a small drawing
//! vocabulary survives: scripting, embedded HTML, external resource loading and
//! excessive geometry are refused. The same rule runs again on the server.

use std::fmt;

/// Largest vector source accepted from the editor.
pub const MAX_SOURCE_BYTES: usize = 256 * 1024;
/// Vectors above this are refused instead of being rasterised.
pub const MAX_SOURCE_DIMENSION: u32 = 4096;

pub struct DesignError(pub String);

impl fmt::Display for DesignError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for DesignError {}

pub(crate) fn reject<T>(reason: &str) -> Result<T, DesignError> {
    Err(DesignError(reason.to_string()))
}

/// A link a delivered signature may carry. Shared with the design validator.
pub(crate) fn safe_link(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
}

/// The sanitised result of an editable vector source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitisedVector {
    pub markup: String,
    pub width: u32,
    pub height: u32,
    /// Text carried by `<text>` nodes, used for the plain-text alternative.
    pub text: String,
}

/// Restricted drawing primitives. Anything else (scripting, embedded HTML,
/// external references, filters that can fetch, animation) is refused.
const ALLOWED_TAGS: &[&str] = &[
    "svg",
    "g",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "path",
    "text",
    "tspan",
    "title",
    "desc",
    "defs",
    "lineargradient",
    "radialgradient",
    "stop",
];

const FORBIDDEN_TOKENS: &[&str] = &[
    "<script",
    "<foreignobject",
    "<iframe",
    "<embed",
    "<object",
    "<applet",
    "<style",
    "<link",
    "<meta",
    "<image",
    "<use",
    "<animate",
    "<set",
    "<handler",
    "<audio",
    "<video",
    "<canvas",
    "javascript:",
    "vbscript:",
    "data:text/html",
    "data:image/svg",
    "url(",
    "@import",
    "@font-face",
    "<!doctype",
    "<!entity",
    "<?xml-stylesheet",
];

/// A link a delivered signature may carry: navigation only, never a resource.
pub(crate) fn safe_link(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
}

fn contains_event_handler(lowercase: &str) -> bool {
    let bytes = lowercase.as_bytes();
    let mut index = 1usize;
    while index + 2 < bytes.len() {
        let boundary = matches!(
            bytes[index - 1],
            b' ' | b'\t' | b'\n' | b'\r' | b'<' | b'"' | b'\''
        );
        if boundary
            && bytes[index] == b'o'
            && bytes[index + 1] == b'n'
            && bytes[index + 2].is_ascii_alphabetic()
        {
            let mut cursor = index + 3;
            while cursor < bytes.len() && bytes[cursor].is_ascii_alphabetic() {
                cursor += 1;
            }
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'=' {
                return true;
            }
        }
        index += 1;
    }
    false
}

fn numeric_attribute(lowercase: &str, name: &str) -> Option<u32> {
    let needle = format!("{name}=\"");
    let start = lowercase.find(&needle)? + needle.len();
    let rest = lowercase.get(start..)?;
    let end = rest.find('"')?;
    let value = rest.get(..end)?.trim();
    let digits: String = value
        .chars()
        .take_while(|character| character.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok()
}

/// Removes `<tag ...>...</tag>` blocks (case-insensitive) before the allow-list
/// pass, so a refused wrapper cannot smuggle rejected children through.
fn strip_block(source: &str, tag: &str) -> String {
    let lowercase = source.to_ascii_lowercase();
    let open = format!("<{tag}");
    let close = format!("</{tag}");
    let mut result = String::with_capacity(source.len());
    let mut cursor = 0usize;
    while let Some(relative) = lowercase.get(cursor..).and_then(|rest| rest.find(&open)) {
        let start = cursor + relative;
        if let Some(prefix) = source.get(cursor..start) {
            result.push_str(prefix);
        }
        match lowercase.get(start..).and_then(|rest| rest.find(&close)) {
            Some(close_relative) => {
                let close_start = start + close_relative;
                match lowercase.get(close_start..).and_then(|rest| rest.find('>')) {
                    Some(end_relative) => cursor = close_start + end_relative + 1,
                    None => {
                        cursor = source.len();
                    }
                }
            }
            None => {
                cursor = source.len();
            }
        }
    }
    if let Some(tail) = source.get(cursor..) {
        result.push_str(tail);
    }
    result
}

/// Collects the visible text of `<text>` nodes, without markup.
fn vector_text(source: &str) -> String {
    let lowercase = source.to_ascii_lowercase();
    let mut pieces = Vec::new();
    let mut cursor = 0usize;
    while let Some(relative) = lowercase.get(cursor..).and_then(|rest| rest.find("<text")) {
        let open_start = cursor + relative;
        let Some(open_end) = lowercase.get(open_start..).and_then(|rest| rest.find('>')) else {
            break;
        };
        let body_start = open_start + open_end + 1;
        let Some(close_relative) = lowercase
            .get(body_start..)
            .and_then(|rest| rest.find("</text"))
        else {
            break;
        };
        let body_end = body_start + close_relative;
        if let Some(body) = source.get(body_start..body_end) {
            let mut text = String::new();
            let mut in_tag = false;
            for character in body.chars() {
                match character {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    _ if !in_tag => text.push(character),
                    _ => {}
                }
            }
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                pieces.push(trimmed.to_string());
            }
        }
        cursor = body_end + "</text".len();
    }
    pieces.join(" ")
}

/// Validates every element name against the allow-list.
fn check_tags(source: &str) -> Result<(), DesignError> {
    let lowercase = source.to_ascii_lowercase();
    let bytes = lowercase.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let mut cursor = index + 1;
        if cursor < bytes.len() && bytes[cursor] == b'/' {
            cursor += 1;
        }
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        if bytes[cursor] == b'!' || bytes[cursor] == b'?' {
            return reject("signature-source-active-content");
        }
        let name_start = cursor;
        while cursor < bytes.len()
            && (bytes[cursor].is_ascii_alphanumeric()
                || bytes[cursor] == b'-'
                || bytes[cursor] == b':')
        {
            cursor += 1;
        }
        if cursor == name_start {
            index += 1;
            continue;
        }
        let name = lowercase.get(name_start..cursor).unwrap_or_default();
        let name = name.rsplit(':').next().unwrap_or(name);
        if !ALLOWED_TAGS.contains(&name) {
            return reject("signature-source-active-content");
        }
        index = cursor;
    }
    Ok(())
}

fn check_attributes(source: &str) -> Result<(), DesignError> {
    let lowercase = source.to_ascii_lowercase();
    if contains_event_handler(&lowercase) {
        return reject("signature-source-active-content");
    }
    for attribute in [
        "href",
        "xlink:href",
        "src",
        "srcset",
        "poster",
        "data",
        "action",
        "formaction",
    ] {
        let needle = format!("{attribute}=\"");
        let mut cursor = 0usize;
        while let Some(relative) = lowercase.get(cursor..).and_then(|rest| rest.find(&needle)) {
            let start = cursor + relative + needle.len();
            let Some(end) = lowercase.get(start..).and_then(|rest| rest.find('"')) else {
                break;
            };
            let value = lowercase.get(start..start + end).unwrap_or_default().trim();
            if !value.is_empty() && !value.starts_with('#') {
                // A signature may link out, but it may never load a resource.
                if attribute == "href" || attribute == "xlink:href" {
                    if !(value.starts_with("https://")
                        || value.starts_with("http://")
                        || value.starts_with("mailto:")
                        || value.starts_with("tel:"))
                    {
                        return reject("signature-source-external-resource");
                    }
                } else {
                    return reject("signature-source-external-resource");
                }
            }
            cursor = start + end + 1;
        }
    }
    Ok(())
}

/// Sanitises an editable vector source and returns its bounded geometry.
pub fn sanitize_svg(source: &str) -> Result<SanitisedVector, DesignError> {
    if source.trim().is_empty() {
        return reject("signature-source-empty");
    }
    if source.len() > MAX_SOURCE_BYTES {
        return reject("signature-source-too-large");
    }
    let lowercase = source.to_ascii_lowercase();
    for token in FORBIDDEN_TOKENS {
        if lowercase.contains(token) {
            return reject("signature-source-active-content");
        }
    }
    check_attributes(source)?;

    let mut cleaned = source.to_string();
    for tag in [
        "script",
        "foreignobject",
        "iframe",
        "object",
        "embed",
        "style",
        "image",
    ] {
        cleaned = strip_block(&cleaned, tag);
    }
    check_tags(&cleaned)?;

    let width = numeric_attribute(&lowercase, "width").unwrap_or(0);
    let height = numeric_attribute(&lowercase, "height").unwrap_or(0);
    let (width, height) = if width > 0 && height > 0 {
        (width, height)
    } else {
        // Fall back to the viewBox geometry (`min-x min-y width height`).
        let needle = "viewbox=\"";
        let start = lowercase
            .find(needle)
            .map(|index| index + needle.len())
            .ok_or_else(|| DesignError("signature-source-dimensions".to_string()))?;
        let rest = lowercase
            .get(start..)
            .ok_or_else(|| DesignError("signature-source-dimensions".to_string()))?;
        let end = rest
            .find('"')
            .ok_or_else(|| DesignError("signature-source-dimensions".to_string()))?;
        let parts: Vec<u32> = rest
            .get(..end)
            .unwrap_or_default()
            .split(|character: char| character.is_whitespace() || character == ',')
            .filter_map(|part| part.parse::<u32>().ok())
            .collect();
        if parts.len() != 4 {
            return reject("signature-source-dimensions");
        }
        (parts[2], parts[3])
    };
    if width == 0 || height == 0 || width > MAX_SOURCE_DIMENSION || height > MAX_SOURCE_DIMENSION {
        return reject("signature-source-dimensions");
    }

    Ok(SanitisedVector {
        markup: cleaned.trim().to_string(),
        width,
        height,
        text: vector_text(source),
    })
}

/// Sanitises the delivered HTML of a signature authored as editable source.
///
/// The output may carry formatted text and links, but no scripting, no
/// stylesheet and no image other than a `cid:` inline part produced here.
pub fn sanitize_output_html(html: &str) -> Result<String, DesignError> {
    if html.len() > MAX_SOURCE_BYTES {
        return reject("signature-source-too-large");
    }
    let lowercase = html.to_ascii_lowercase();
    for token in FORBIDDEN_TOKENS {
        if lowercase.contains(token) {
            return reject("signature-source-active-content");
        }
    }
    if contains_event_handler(&lowercase) || lowercase.contains("javascript:") {
        return reject("signature-source-active-content");
    }
    let mut cleaned = html.to_string();
    for tag in [
        "script", "style", "iframe", "object", "embed", "link", "meta", "image",
    ] {
        cleaned = strip_block(&cleaned, tag);
    }
    // Every link must be a user-actionable scheme and every image a cid part.
    let lower = cleaned.to_ascii_lowercase();
    for attribute in ["href=\"", "src=\""] {
        let mut cursor = 0usize;
        while let Some(relative) = lower.get(cursor..).and_then(|rest| rest.find(attribute)) {
            let start = cursor + relative + attribute.len();
            let Some(end) = lower.get(start..).and_then(|rest| rest.find('"')) else {
                break;
            };
            let value = lower.get(start..start + end).unwrap_or_default().trim();
            let allowed = if attribute == "src=\"" {
                value.starts_with("cid:")
            } else {
                value.is_empty()
                    || value.starts_with('#')
                    || value.starts_with("cid:")
                    || safe_link(value)
            };
            if !allowed {
                return reject("signature-source-external-resource");
            }
            cursor = start + end + 1;
        }
    }
    Ok(cleaned.trim().to_string())
}
