//! Mail signature design: editable source, sanitised vector, bounded JPEG (#3484).
//!
//! The signature editor keeps three representations apart:
//!
//! * `source_svg` — what the user edits (a restricted vector document);
//! * `design_json` — the guided layout (logo, lines, links, per-account use);
//! * `content_html` / `content_plain` — the output appended to delivered mail.
//!
//! Nothing here trusts the browser. A vector source is sanitised against an
//! allow-list, active content and any external resource loading are refused,
//! and the delivered image must be a real JPEG within a bounded size. The JPEG
//! is re-encoded over an explicit background, so a transparent or animated
//! upload cannot reach a recipient, and it is never published as a public
//! asset: it travels as an inline MIME part with a matching Content-ID.

use base64::{engine::general_purpose::STANDARD, Engine as _};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ImageFormat, ImageReader, Rgba, RgbaImage};
use serde_json::{json, Map, Value};
use std::fmt;

/// Largest vector source accepted from the editor.
pub const MAX_SOURCE_BYTES: usize = 256 * 1024;
/// Vectors above this are refused instead of being rasterised.
pub const MAX_SOURCE_DIMENSION: u32 = 4096;
/// Delivered JPEG bounds (high resolution, still bounded).
pub const MAX_JPEG_DIMENSION: u32 = 1600;
pub const MIN_JPEG_DIMENSION: u32 = 32;
/// Largest uploaded raster accepted before decoding.
pub const MAX_JPEG_BYTES: usize = 3 * 1024 * 1024;
/// Longest alternative text carried by the inline part.
pub const MAX_ALT_CHARS: usize = 200;
/// Longest guided-design text line.
pub const MAX_LINE_CHARS: usize = 160;

/// Why a signature could not be accepted. The message is safe to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesignError(pub String);

impl fmt::Display for DesignError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for DesignError {}

fn reject<T>(reason: &str) -> Result<T, DesignError> {
    Err(DesignError(reason.to_string()))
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

fn trimmed(value: Option<&Value>, limit: usize) -> Result<String, DesignError> {
    let text = match value {
        Some(Value::String(text)) => text.trim().to_string(),
        Some(Value::Null) | None => String::new(),
        _ => return reject("signature-design-invalid"),
    };
    if text.chars().count() > limit {
        return reject("signature-design-too-long");
    }
    Ok(text)
}

fn safe_link(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    lower.starts_with("https://")
        || lower.starts_with("http://")
        || lower.starts_with("mailto:")
        || lower.starts_with("tel:")
}

/// Validates the guided layout and keeps only the fields it knows.
pub fn sanitize_design(input: &Value) -> Result<Value, DesignError> {
    let object = match input {
        Value::Object(map) => map,
        Value::Null => return Ok(json!({})),
        _ => return reject("signature-design-invalid"),
    };
    if object.len() > 64 {
        return reject("signature-design-invalid");
    }
    let mut out = Map::new();
    let layout = trimmed(object.get("layout"), 16)?;
    out.insert(
        "layout".to_string(),
        json!(if layout == "inline" {
            "inline"
        } else {
            "stacked"
        }),
    );
    for key in ["accent", "background", "logo_alt"] {
        let value = trimmed(object.get(key), MAX_LINE_CHARS)?;
        if key != "logo_alt" && !value.is_empty() && !parse_hex_color(&value).is_some() {
            return reject("signature-design-invalid");
        }
        out.insert(key.to_string(), json!(value));
    }
    let name = trimmed(object.get("name"), MAX_LINE_CHARS)?;
    let role = trimmed(object.get("role"), MAX_LINE_CHARS)?;
    let email = trimmed(object.get("email"), MAX_LINE_CHARS)?;
    let phone = trimmed(object.get("phone"), MAX_LINE_CHARS)?;
    out.insert("name".to_string(), json!(name));
    out.insert("role".to_string(), json!(role));
    out.insert("email".to_string(), json!(email));
    out.insert("phone".to_string(), json!(phone));

    let mut links = Vec::new();
    if let Some(Value::Array(items)) = object.get("links") {
        if items.len() > 8 {
            return reject("signature-design-invalid");
        }
        for item in items {
            let label = trimmed(item.get("label"), MAX_LINE_CHARS)?;
            let href = trimmed(item.get("href"), 512)?;
            if href.is_empty() || !safe_link(&href) {
                return reject("signature-design-invalid-link");
            }
            links.push(json!({ "label": label, "href": href }));
        }
    }
    out.insert("links".to_string(), Value::Array(links));

    let mut accounts = Vec::new();
    if let Some(Value::Array(items)) = object.get("accounts") {
        if items.len() > 32 {
            return reject("signature-design-invalid");
        }
        for item in items {
            let id = trimmed(Some(item), 64)?;
            if !id.is_empty() && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
                accounts.push(json!(id));
            }
        }
    }
    out.insert("accounts".to_string(), Value::Array(accounts));
    let use_new = object
        .get("use_new")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let use_reply = object
        .get("use_reply")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    out.insert("use_new".to_string(), json!(use_new));
    out.insert("use_reply".to_string(), json!(use_reply));

    if let Some(logo) = object.get("logo_svg") {
        let logo = match logo {
            Value::String(text) if !text.trim().is_empty() => {
                let sanitised = sanitize_svg(text)?;
                json!(sanitised.markup)
            }
            Value::Null => Value::Null,
            _ => return reject("signature-design-invalid"),
        };
        out.insert("logo_svg".to_string(), logo);
    }
    Ok(Value::Object(out))
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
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

fn parse_hex_color(value: &str) -> Option<[u8; 3]> {
    let hex = value.trim().trim_start_matches('#');
    let expanded = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => return None,
    };
    let red = u8::from_str_radix(expanded.get(0..2)?, 16).ok()?;
    let green = u8::from_str_radix(expanded.get(2..4)?, 16).ok()?;
    let blue = u8::from_str_radix(expanded.get(4..6)?, 16).ok()?;
    Some([red, green, blue])
}

/// Builds the delivered HTML. The JPEG is referenced by `cid:` only; when a
/// client blocks images the name, role, contact lines and links stay readable.
pub fn design_html(design: &Value, content_id: Option<&str>) -> String {
    let text = |key: &str| {
        design
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let accent = parse_hex_color(&text("accent"))
        .map(|rgb| format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]))
        .unwrap_or_else(|| "#1f2937".to_string());
    let layout = if text("layout") == "inline" {
        "inline"
    } else {
        "block"
    };
    let mut html = String::from("<div class=\"gb-signature\" style=\"margin-top:16px;padding-top:12px;border-top:1px solid #d1d5db;font-family:system-ui,sans-serif;font-size:13px;line-height:1.5;color:#111827;\">");
    if let Some(cid) = content_id {
        let alt = escape_html(&text("logo_alt"));
        html.push_str(&format!(
            "<img src=\"cid:{cid}\" alt=\"{alt}\" width=\"320\" style=\"display:block;max-width:320px;height:auto;margin:0 0 8px 0;\" />"
        ));
    }
    html.push_str(&format!("<div style=\"display:{layout};\">"));
    let name = text("name");
    if !name.is_empty() {
        html.push_str(&format!(
            "<strong style=\"color:{accent};\">{}</strong>",
            escape_html(&name)
        ));
    }
    for key in ["role", "email", "phone"] {
        let value = text(key);
        if value.is_empty() {
            continue;
        }
        let rendered = if key == "email" && value.contains('@') {
            format!(
                "<a href=\"mailto:{}\" style=\"color:{accent};text-decoration:none;\">{}</a>",
                escape_html(&value),
                escape_html(&value)
            )
        } else {
            escape_html(&value)
        };
        html.push_str(&format!("<div>{rendered}</div>"));
    }
    if let Some(Value::Array(links)) = design.get("links") {
        html.push_str("<div>");
        for (index, link) in links.iter().enumerate() {
            let label = link
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let href = link.get("href").and_then(Value::as_str).unwrap_or_default();
            let label = if label.is_empty() { href } else { label };
            if index > 0 {
                html.push_str(" · ");
            }
            html.push_str(&format!(
                "<a href=\"{}\" style=\"color:{accent};text-decoration:none;\">{}</a>",
                escape_html(href),
                escape_html(label)
            ));
        }
        html.push_str("</div>");
    }
    html.push_str("</div></div>");
    html
}

/// Plain-text alternative: links stay usable as `label <href>`.
pub fn design_text(design: &Value, vector_text: &str) -> String {
    let mut lines = Vec::new();
    for key in ["name", "role", "email", "phone"] {
        if let Some(value) = design.get(key).and_then(Value::as_str) {
            if !value.trim().is_empty() {
                lines.push(value.trim().to_string());
            }
        }
    }
    if let Some(Value::Array(links)) = design.get("links") {
        for link in links {
            let label = link
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let href = link.get("href").and_then(Value::as_str).unwrap_or_default();
            if !href.is_empty() {
                lines.push(if label.is_empty() {
                    href.to_string()
                } else {
                    format!("{label} <{href}>")
                });
            }
        }
    }
    if !vector_text.trim().is_empty() {
        lines.push(vector_text.trim().to_string());
    }
    lines.join("\n")
}

/// A JPEG ready to travel as an inline MIME part.
#[derive(Debug, Clone)]
pub struct PreparedImage {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub content_id: String,
    pub alt: String,
}

/// Validates an uploaded JPEG, flattens it over an explicit background,
/// bounds its dimensions and re-encodes it (no transparency, no metadata).
pub fn prepare_jpeg(
    encoded_base64: &str,
    background: &str,
    alt: &str,
    content_id: Option<&str>,
) -> Result<PreparedImage, DesignError> {
    let payload = encoded_base64.trim();
    let payload = match payload.split_once(";base64,") {
        Some((_, rest)) => rest,
        None => payload,
    };
    if payload.is_empty() {
        return reject("signature-image-missing");
    }
    let bytes = STANDARD
        .decode(payload)
        .map_err(|_| DesignError("signature-image-invalid".to_string()))?;
    if bytes.len() > MAX_JPEG_BYTES {
        return reject("signature-image-too-large");
    }
    if bytes.len() < 4 || bytes.get(0..2) != Some(&[0xFF, 0xD8]) {
        return reject("signature-image-not-jpeg");
    }
    let reader = ImageReader::with_format(std::io::Cursor::new(&bytes), ImageFormat::Jpeg);
    let (width, height) = reader
        .into_dimensions()
        .map_err(|_| DesignError("signature-image-invalid".to_string()))?;
    if width < MIN_JPEG_DIMENSION
        || height < MIN_JPEG_DIMENSION
        || width > MAX_SOURCE_DIMENSION
        || height > MAX_SOURCE_DIMENSION
    {
        return reject("signature-image-dimensions");
    }

    let decoded = image::load_from_memory_with_format(&bytes, ImageFormat::Jpeg)
        .map_err(|_| DesignError("signature-image-invalid".to_string()))?;
    let rgb = parse_hex_color(background).unwrap_or([255, 255, 255]);
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([rgb[0], rgb[1], rgb[2], 255]));
    image::imageops::overlay(&mut canvas, &decoded.to_rgba8(), 0, 0);

    let (final_image, final_width, final_height) =
        if width > MAX_JPEG_DIMENSION || height > MAX_JPEG_DIMENSION {
            let scale = (MAX_JPEG_DIMENSION as f64 / width.max(height) as f64).min(1.0);
            let target_width = ((width as f64 * scale).round() as u32).max(MIN_JPEG_DIMENSION);
            let target_height = ((height as f64 * scale).round() as u32).max(MIN_JPEG_DIMENSION);
            (
                DynamicImage::ImageRgba8(image::imageops::resize(
                    &canvas,
                    target_width,
                    target_height,
                    FilterType::Lanczos3,
                )),
                target_width,
                target_height,
            )
        } else {
            (DynamicImage::ImageRgba8(canvas), width, height)
        };

    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 88)
        .encode_image(&final_image.to_rgb8())
        .map_err(|_| DesignError("signature-image-encode-failed".to_string()))?;
    let alt = alt.trim();
    let alt = if alt.is_empty() {
        "Signature".to_string()
    } else {
        alt.chars().take(MAX_ALT_CHARS).collect()
    };
    let content_id = match content_id {
        Some(existing) if !existing.trim().is_empty() => existing.trim().to_string(),
        _ => format!("signature-{}@generalbots", uuid::Uuid::new_v4()),
    };
    let content_id = content_id
        .chars()
        .filter(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '@' | '.' | '-' | '_')
        })
        .collect::<String>();
    if content_id.is_empty() || !content_id.contains('@') {
        return reject("signature-image-content-id");
    }
    Ok(PreparedImage {
        jpeg,
        width: final_width,
        height: final_height,
        content_id,
        alt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_script_and_external_resources() {
        assert!(
            sanitize_svg("<svg width=\"100\" height=\"40\"><script>x()</script></svg>").is_err()
        );
        assert!(sanitize_svg(
            "<svg width=\"100\" height=\"40\"><image href=\"https://tracker.example/x.png\"/></svg>"
        )
        .is_err());
        assert!(sanitize_svg(
            "<svg width=\"100\" height=\"40\"><rect onload=\"alert(1)\" width=\"10\" height=\"10\"/></svg>"
        )
        .is_err());
    }

    #[test]
    fn rejects_excessive_dimensions() {
        assert!(sanitize_svg("<svg width=\"99999\" height=\"40\"></svg>").is_err());
        assert!(sanitize_svg(
            "<svg viewBox=\"0 0 200 80\"><rect width=\"10\" height=\"10\"/></svg>"
        )
        .is_ok());
    }

    #[test]
    fn keeps_restricted_vector_and_text() {
        let result = sanitize_svg(
            "<svg viewBox=\"0 0 320 80\"><rect width=\"320\" height=\"80\" fill=\"#fff\"/><text x=\"8\" y=\"40\">Ana &amp; Co</text></svg>",
        );
        let Ok(vector) = result else {
            panic!("restricted vector should be accepted");
        };
        assert_eq!(vector.width, 320);
        assert_eq!(vector.height, 80);
        assert!(vector.text.contains("Ana"));
    }

    #[test]
    fn design_links_must_be_safe() {
        let invalid =
            json!({ "name": "Ana", "links": [{ "label": "x", "href": "javascript:alert(1)" }] });
        assert!(sanitize_design(&invalid).is_err());
        let valid = json!({ "name": "Ana", "role": "Ops", "email": "ana@example.com" });
        assert!(sanitize_design(&valid).is_ok());
    }

    #[test]
    fn output_escapes_text_and_names_the_content_id() {
        let design = json!({ "name": "<Ana>", "email": "ana@example.com" });
        let html = design_html(&design, Some("signature-1@generalbots"));
        assert!(!html.contains("<Ana>"));
        assert!(html.contains("cid:signature-1@generalbots"));
        assert!(html.contains("mailto:ana@example.com"));
    }

    #[test]
    fn jpeg_must_be_bounded_and_real() {
        assert!(prepare_jpeg("bm90IGEganBlZw==", "#fff", "alt", None).is_err());
        assert!(prepare_jpeg("", "#fff", "alt", None).is_err());
    }
}
