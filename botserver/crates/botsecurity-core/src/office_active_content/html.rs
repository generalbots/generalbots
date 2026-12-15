use super::classify::{contains_tag, decode_entities, normalized_url};
use super::{
    classify_target, policy_table, ContentAction, ContentFeature, ConversionReceipt,
    ConversionSurface, PolicyTable, TargetClass,
};

/// A sanitized HTML fragment plus the receipt describing the removals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SanitizedFragment {
    pub html: String,
    pub receipt: ConversionReceipt,
}

/// Removes active markup from an Office preview or export fragment.
///
/// The scanner is deliberately textual and dependency-free: it never parses
/// user markup into a live DOM, never resolves a URL and never loads a
/// stylesheet. Unknown tags are unwrapped (the tag disappears, its text
/// stays), which is fail-closed without turning a formatting quirk into a
/// blank preview.
#[must_use]
pub fn sanitize_html_fragment(input: &str, surface: ConversionSurface) -> SanitizedFragment {
    let table = policy_table();
    let mut output = String::with_capacity(input.len());
    let mut receipt = ConversionReceipt::default();
    let bytes = input.as_bytes();
    let mut index = 0usize;

    while index < bytes.len() {
        if bytes[index] != b'<' {
            let start = index;
            while index < bytes.len() && bytes[index] != b'<' {
                index += 1;
            }
            output.push_str(&input[start..index]);
            continue;
        }
        if input[index..].starts_with("<!--") {
            match input[index + 4..].find("-->") {
                Some(end) => index += 4 + end + 3,
                None => break,
            }
            continue;
        }
        let Some(tag_end) = find_tag_end(input, index) else {
            receipt.record(
                ContentFeature::UnknownType,
                &input[index..],
                ContentAction::FailClosed,
            );
            break;
        };
        let raw_tag = &input[index..=tag_end];
        index = tag_end + 1;
        let inner = &raw_tag[1..raw_tag.len() - 1];
        let trimmed = inner.trim();
        if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('?') {
            receipt.record(
                ContentFeature::UnsupportedMetadata,
                "declaration",
                ContentAction::Neutralize,
            );
            continue;
        }
        let closing = trimmed.starts_with('/');
        let self_closing = trimmed.trim_end().ends_with('/');
        let body = if closing {
            trimmed[1..].trim_start()
        } else if self_closing {
            trimmed.trim_end_matches('/').trim_end()
        } else {
            trimmed
        };
        let name_len: usize = body
            .chars()
            .take_while(|character| {
                character.is_ascii_alphanumeric() || *character == ':' || *character == '-'
            })
            .map(char::len_utf8)
            .sum();
        let name = body[..name_len].to_ascii_lowercase();
        if name.is_empty() {
            receipt.record(
                ContentFeature::UnsupportedMetadata,
                "empty-tag",
                ContentAction::Neutralize,
            );
            continue;
        }

        if contains_tag(&table.html.blocked_tags, &name) {
            if !closing {
                let feature = blocked_feature(table, &name);
                receipt.apply(feature, &name, surface);
                if !self_closing {
                    skip_tag_body(input, &mut index, &name);
                }
            }
            continue;
        }

        if !contains_tag(&table.html.allowed_tags, &name) {
            if !closing {
                receipt.record_unsupported(ContentFeature::UnsupportedMetadata, &name);
            }
            continue;
        }

        if closing {
            output.push_str("</");
            output.push_str(&name);
            output.push('>');
            continue;
        }

        let attributes = parse_attributes(&body[name_len..]);
        let keep = clean_attributes(&name, attributes, table, surface, &mut receipt);
        let Some(attributes) = keep else {
            continue;
        };
        output.push('<');
        output.push_str(&name);
        for attribute in attributes {
            push_attribute(&mut output, &attribute);
        }
        if self_closing {
            output.push_str(" />");
        } else {
            output.push('>');
        }
    }

    SanitizedFragment {
        html: output,
        receipt,
    }
}

/// Finds the closing `>` of a tag without treating a `>` inside a quoted
/// attribute value as the end. Data URIs and inline SVG payloads commonly
/// contain both quote characters and `>`; a naive scanner would split the tag.
fn find_tag_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut quote = 0u8;
    let mut index = start.saturating_add(1);
    while index < bytes.len() {
        let byte = bytes[index];
        if quote == 0 {
            if byte == b'"' || byte == b'\'' {
                quote = byte;
            } else if byte == b'>' {
                return Some(index);
            }
        } else if byte == quote {
            quote = 0;
        }
        index += 1;
    }
    None
}

fn blocked_feature(table: &PolicyTable, name: &str) -> ContentFeature {
    if contains_tag(&table.html.interactive_tags, name) {
        ContentFeature::InteractiveField
    } else if contains_tag(&table.html.remote_media_tags, name) {
        ContentFeature::RemoteImage
    } else if name == "script" {
        ContentFeature::Script
    } else if matches!(name.as_str(), "style" | "link" | "meta" | "base") {
        ContentFeature::ExternalLink
    } else {
        ContentFeature::EmbeddedObject
    }
}

/// Skips the body of a blocked container tag (for example `<script>…</script>`)
/// so its text never leaks into the fragment as visible content.
fn skip_tag_body(input: &str, index: &mut usize, name: &str) {
    let needle = format!("</{name}");
    let Some(position) = find_ascii_case_insensitive(input, *index, &needle) else {
        return;
    };
    if let Some(end) = input[position..].find('>') {
        *index = position + end + 1;
    }
}

/// ASCII case-insensitive search that does not allocate a lower-cased copy of
/// the remaining document for every blocked tag.
fn find_ascii_case_insensitive(input: &str, start: usize, needle: &str) -> Option<usize> {
    let bytes = input.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || start >= bytes.len() {
        return None;
    }
    let mut index = start;
    while index + needle.len() <= bytes.len() {
        if bytes[index..index + needle.len()].eq_ignore_ascii_case(needle) {
            return Some(index);
        }
        index += 1;
    }
    None
}

#[derive(Debug, Clone)]
struct Attribute {
    name: String,
    value: Option<String>,
}

fn parse_attributes(body: &str) -> Vec<Attribute> {
    let mut attributes = Vec::new();
    let bytes = body.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        while index < bytes.len() && is_space(bytes[index]) {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'/' {
            break;
        }
        let start = index;
        while index < bytes.len()
            && !is_space(bytes[index])
            && bytes[index] != b'='
            && bytes[index] != b'/'
        {
            index += 1;
        }
        let name = body[start..index].to_string();
        while index < bytes.len() && is_space(bytes[index]) {
            index += 1;
        }
        let mut value = None;
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
            while index < bytes.len() && is_space(bytes[index]) {
                index += 1;
            }
            if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
                let quote = bytes[index];
                index += 1;
                let value_start = index;
                while index < bytes.len() && bytes[index] != quote {
                    index += 1;
                }
                value = Some(body[value_start..index].to_string());
                if index < bytes.len() {
                    index += 1;
                }
            } else {
                let value_start = index;
                while index < bytes.len() && !is_space(bytes[index]) && bytes[index] != b'>' {
                    index += 1;
                }
                value = Some(body[value_start..index].to_string());
            }
        }
        if !name.is_empty() {
            attributes.push(Attribute { name, value });
        }
    }
    attributes
}

fn clean_attributes(
    tag: &str,
    attributes: Vec<Attribute>,
    table: &PolicyTable,
    surface: ConversionSurface,
    receipt: &mut ConversionReceipt,
) -> Option<Vec<Attribute>> {
    let mut kept = Vec::new();
    let mut drop_tag = false;
    for attribute in attributes {
        let name = attribute.name.to_ascii_lowercase();
        if name.starts_with(table.html.event_prefix.as_str()) {
            receipt.apply(ContentFeature::Script, &name, surface);
            continue;
        }
        if name == "srcdoc" {
            receipt.apply(ContentFeature::Script, &name, surface);
            continue;
        }
        if name == "style" {
            if let Some(value) = &attribute.value {
                let lowered = value.to_ascii_lowercase();
                if lowered.contains("url(")
                    || lowered.contains("@import")
                    || lowered.contains("expression(")
                    || lowered.contains("behavior:")
                    || lowered.contains("-moz-binding")
                    || lowered.contains("javascript:")
                {
                    receipt.apply(ContentFeature::ExternalLink, "style", surface);
                    continue;
                }
            }
            kept.push(attribute);
            continue;
        }
        if !contains_tag(&table.html.url_attributes, &name) {
            kept.push(attribute);
            continue;
        }
        let value = attribute.value.as_deref().unwrap_or("");
        match name.as_str() {
            "href" if tag == "a" => {
                let target = classify_target(value);
                if target == TargetClass::Internal && value.trim_start().starts_with('#') {
                    kept.push(attribute);
                    receipt.preserved = receipt.preserved.saturating_add(1);
                } else {
                    match target {
                        TargetClass::Script => {
                            receipt.apply(ContentFeature::Script, &name, surface);
                        }
                        _ => {
                            receipt.apply(ContentFeature::ExternalLink, &name, surface);
                        }
                    }
                }
            }
            "src" | "xlink:href" if tag == "img" => {
                if is_safe_image(table, value) {
                    kept.push(attribute);
                    receipt.preserved = receipt.preserved.saturating_add(1);
                } else {
                    match classify_target(value) {
                        TargetClass::Script => {
                            receipt.apply(ContentFeature::Script, &name, surface);
                        }
                        _ => {
                            receipt.apply(ContentFeature::RemoteImage, &name, surface);
                        }
                    }
                    drop_tag = true;
                }
            }
            _ => match classify_target(value) {
                TargetClass::Internal => kept.push(attribute),
                TargetClass::Script => {
                    receipt.apply(ContentFeature::Script, &name, surface);
                }
                _ if matches!(name.as_str(), "poster" | "background" | "srcset") => {
                    receipt.apply(ContentFeature::RemoteImage, &name, surface);
                }
                _ => {
                    receipt.apply(ContentFeature::ExternalLink, &name, surface);
                }
            },
        }
    }
    if drop_tag {
        None
    } else {
        Some(kept)
    }
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

fn is_safe_image(table: &PolicyTable, value: &str) -> bool {
    let normalized = normalized_url(&decode_entities(value)).to_ascii_lowercase();
    if !normalized.starts_with(table.html.safe_image_prefix.as_str()) {
        return false;
    }
    !table
        .html
        .script_image_prefixes
        .iter()
        .any(|prefix| normalized.starts_with(prefix.as_str()))
}

fn push_attribute(output: &mut String, attribute: &Attribute) {
    output.push(' ');
    output.push_str(&attribute.name);
    if let Some(value) = &attribute.value {
        output.push_str("=\"");
        output.push_str(&escape_attribute(value));
        output.push('"');
    }
}

fn escape_attribute(value: &str) -> String {
    value
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
