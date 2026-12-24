//! #4719 — bounded XML depth and relationship-graph checks for the hostile gate.
//!
//! Valid OOXML packages stay well below these ceilings (bundled corpus peaks at
//! depth 19, valid PowerPoint master/layout 2-cycles, relationship chain depth
//! 6), so valid files keep working while hostile deep XML, alias collisions,
//! giant relationship graphs and long/self cycles fail closed.

use std::collections::{BTreeMap, BTreeSet};

use super::{validate_relationship_target, UploadError};

/// #4719 — bounded ceilings for XML depth and relationship-graph checks.
///
/// Real OOXML packages stay well below these ceilings (the bundled corpus peaks
/// at depth 19 and valid PowerPoint master/layout 2-cycles), so valid files keep
/// working while hostile deep XML, giant relationship graphs and long cycles
/// fail closed with a typed `ArchiveUnsafe` refusal.
const MAX_XML_DEPTH: usize = 256;
const MAX_RELATIONSHIP_EDGES: usize = 10_000;
const MAX_RELATIONSHIP_CHAIN_DEPTH: usize = 64;
/// PowerPoint master <-> layout relationships form valid 2-node cycles; longer
/// cycles and self-loops are refused.
const MAX_RELATIONSHIP_CYCLE_LENGTH: usize = 2;
const MAX_RELATIONSHIP_CYCLES: usize = 1024;

/// A DOCTYPE is the only place an internal/external entity can be declared.
/// The first 1 MiB is enough to see a prolog; deeper XML limits are enforced
/// by the streaming scanners at the import boundary. The same bounded window
/// also checks the element nesting depth before any reader sees the part.
pub(super) fn scan_xml_header(body: &[u8]) -> Result<(), UploadError> {
    let upper = body.to_ascii_uppercase();
    if upper.windows(b"<!DOCTYPE".len()).any(|w| w == b"<!DOCTYPE") {
        return Err(UploadError::ArchiveUnsafe {
            reason: "xml doctype",
        });
    }
    scan_xml_depth(body)
}

fn scan_xml_depth(body: &[u8]) -> Result<(), UploadError> {
    let text = String::from_utf8_lossy(body);
    let bytes = text.as_bytes();
    let mut index = 0usize;
    let mut depth = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let rest = &text[index..];
        if rest.starts_with("<!--") {
            let Some(end) = rest[4..].find("-->") else {
                break;
            };
            index += 4 + end + 3;
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let Some(end) = rest[9..].find("]]>") else {
                break;
            };
            index += 9 + end + 3;
            continue;
        }
        if rest.starts_with("<?") {
            let Some(end) = rest[2..].find("?>") else {
                break;
            };
            index += 2 + end + 2;
            continue;
        }
        let mut cursor = index + 1;
        let mut quote: Option<u8> = None;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if let Some(quote_byte) = quote {
                if byte == quote_byte {
                    quote = None;
                }
            } else if byte == b'"' || byte == b'\'' {
                quote = Some(byte);
            } else if byte == b'>' {
                break;
            }
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        let tag = text[index + 1..cursor].trim();
        if tag.starts_with('/') {
            depth = depth.saturating_sub(1);
        } else if !tag.starts_with('!') && !tag.ends_with('/') && !tag.is_empty() {
            depth += 1;
            if depth > MAX_XML_DEPTH {
                return Err(UploadError::ArchiveUnsafe {
                    reason: "xml depth",
                });
            }
        }
        index = cursor + 1;
    }
    Ok(())
}

pub(super) fn entry_alias(name: &str) -> String {
    let mut segments: Vec<String> = Vec::new();
    for segment in name
        .replace('\\', "/")
        .to_ascii_lowercase()
        .split('/')
    {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other.to_string()),
        }
    }
    segments.join("/")
}

fn relationship_owner(rel_part: &str) -> String {
    if rel_part == "_rels/.rels" {
        return String::new();
    }
    match rel_part.rsplit_once('/') {
        Some((dir, file)) => {
            let file = file.strip_suffix(".rels").unwrap_or(file);
            if dir == "_rels" {
                file.to_string()
            } else {
                let parent = dir.strip_suffix("/_rels").unwrap_or(dir);
                format!("{parent}/{file}")
            }
        }
        None => String::new(),
    }
}

fn relationship_tags(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        if bytes[index] != b'<' {
            index += 1;
            continue;
        }
        let rest = &text[index..];
        if rest.starts_with("<!--") {
            let Some(end) = rest[4..].find("-->") else {
                break;
            };
            index += 4 + end + 3;
            continue;
        }
        if rest.starts_with("<![CDATA[") {
            let Some(end) = rest[9..].find("]]>") else {
                break;
            };
            index += 9 + end + 3;
            continue;
        }
        if rest.starts_with("<?") {
            let Some(end) = rest[2..].find("?>") else {
                break;
            };
            index += 2 + end + 2;
            continue;
        }
        let mut cursor = index + 1;
        let mut quote: Option<u8> = None;
        while cursor < bytes.len() {
            let byte = bytes[cursor];
            if let Some(quote_byte) = quote {
                if byte == quote_byte {
                    quote = None;
                }
            } else if byte == b'"' || byte == b'\'' {
                quote = Some(byte);
            } else if byte == b'>' {
                break;
            }
            cursor += 1;
        }
        if cursor >= bytes.len() {
            break;
        }
        let inner = text[index + 1..cursor].trim_start();
        if !inner.starts_with('/') && !inner.starts_with('!') {
            let name_end = inner
                .find(|ch: char| ch.is_ascii_whitespace() || ch == '/' || ch == '>')
                .unwrap_or(inner.len());
            let name = &inner[..name_end];
            if name.rsplit(':').next().unwrap_or(name) == "Relationship" {
                out.push(&text[index..=cursor]);
            }
        }
        index = cursor + 1;
    }
    out
}

fn resolve_internal_target(owner_part: &str, raw_target: &str) -> Option<String> {
    let target = raw_target
        .trim()
        .split(['#', '?'])
        .next()
        .unwrap_or("")
        .trim();
    if target.is_empty() || target.starts_with("//") || has_uri_scheme(target) {
        return None;
    }
    let mut segments: Vec<String> = Vec::new();
    if !target.starts_with('/') {
        let owner = relationship_owner(owner_part);
        if let Some((dir, _)) = owner.rsplit_once('/') {
            for part in dir.split('/') {
                if !part.is_empty() {
                    segments.push(part.to_ascii_lowercase());
                }
            }
        }
    }
    let rest = target.strip_prefix('/').unwrap_or(target);
    for part in rest.replace('\\', "/").split('/') {
        match part {
            "" | "." => {}
            ".." => {
                segments.pop()?;
            }
            other => segments.push(other.to_ascii_lowercase()),
        }
    }
    if segments.is_empty() {
        None
    } else {
        Some(segments.join("/"))
    }
}

pub(super) fn scan_relationship_xml(
    body: &[u8],
    rel_part: &str,
    entries: &BTreeSet<String>,
    edges: &mut BTreeMap<String, BTreeSet<String>>,
) -> Result<(), UploadError> {
    let text = String::from_utf8_lossy(body);
    for target in attribute_values(&text, "Target") {
        validate_relationship_target(&unescape_xml(&target))?;
    }
    let owner = relationship_owner(rel_part);
    for tag in relationship_tags(&text) {
        let external = attribute_values(tag, "TargetMode")
            .iter()
            .any(|mode| mode.eq_ignore_ascii_case("External"));
        if external {
            continue;
        }
        for target in attribute_values(tag, "Target") {
            let decoded = unescape_xml(&target);
            if let Some(resolved) = resolve_internal_target(rel_part, &decoded) {
                if entries.contains(&resolved) {
                    edges.entry(owner.clone()).or_default().insert(resolved);
                }
            }
        }
    }
    Ok(())
}

pub(super) fn validate_relationship_budget(
    edges: &BTreeMap<String, BTreeSet<String>>,
) -> Result<(), UploadError> {
    let edge_count: usize = edges.values().map(BTreeSet::len).sum();
    if edge_count > MAX_RELATIONSHIP_EDGES {
        return Err(UploadError::ArchiveUnsafe {
            reason: "relationship edge budget",
        });
    }
    let mut state: BTreeMap<String, u8> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();
    let mut cycles = 0usize;
    let mut nodes: Vec<String> = edges.keys().cloned().collect();
    for targets in edges.values() {
        for target in targets {
            nodes.push(target.clone());
        }
    }
    nodes.sort();
    nodes.dedup();
    for node in nodes {
        if state.contains_key(&node) {
            continue;
        }
        visit_relationship_node(&node, edges, &mut state, &mut stack, &mut cycles)?;
    }
    Ok(())
}

fn visit_relationship_node(
    node: &str,
    edges: &BTreeMap<String, BTreeSet<String>>,
    state: &mut BTreeMap<String, u8>,
    stack: &mut Vec<String>,
    cycles: &mut usize,
) -> Result<(), UploadError> {
    state.insert(node.to_string(), 1);
    stack.push(node.to_string());
    if let Some(targets) = edges.get(node) {
        for target in targets {
            match state.get(target.as_str()).copied().unwrap_or(0) {
                1 => {
                    let start = stack
                        .iter()
                        .position(|item| item == target)
                        .unwrap_or(0);
                    let length = stack.len() - start;
                    if length == 1 || length > MAX_RELATIONSHIP_CYCLE_LENGTH {
                        return Err(UploadError::ArchiveUnsafe {
                            reason: "relationship cycle",
                        });
                    }
                    *cycles += 1;
                    if *cycles > MAX_RELATIONSHIP_CYCLES {
                        return Err(UploadError::ArchiveUnsafe {
                            reason: "relationship cycle budget",
                        });
                    }
                }
                0 => {
                    if stack.len() >= MAX_RELATIONSHIP_CHAIN_DEPTH {
                        return Err(UploadError::ArchiveUnsafe {
                            reason: "relationship depth budget",
                        });
                    }
                    visit_relationship_node(target, edges, state, stack, cycles)?;
                }
                _ => {}
            }
        }
    }
    stack.pop();
    state.insert(node.to_string(), 2);
    Ok(())
}

pub(super) fn has_uri_scheme(value: &str) -> bool {
    let cut = value.find(['/', '?', '#']).unwrap_or(value.len());
    let head = &value[..cut];
    match head.find(':') {
        Some(position) => {
            position > 0
                && head.as_bytes()[0].is_ascii_alphabetic()
                && head[..position]
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        }
        None => false,
    }
}

fn attribute_values(text: &str, attribute: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let needle = attribute.as_bytes();
    let mut values = Vec::new();
    let mut position = 0usize;
    while position + needle.len() <= bytes.len() {
        if &bytes[position..position + needle.len()] == needle {
            let mut cursor = position + needle.len();
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor < bytes.len() && bytes[cursor] == b'=' {
                cursor += 1;
                while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                    cursor += 1;
                }
                if cursor < bytes.len() && matches!(bytes[cursor], b'"' | b'\'') {
                    let quote = bytes[cursor];
                    cursor += 1;
                    let value_start = cursor;
                    while cursor < bytes.len() && bytes[cursor] != quote {
                        cursor += 1;
                    }
                    if let Ok(value) =
                        std::str::from_utf8(&bytes[value_start..cursor.min(bytes.len())])
                    {
                        if !value.is_empty() {
                            values.push(value.to_string());
                        }
                    }
                    position = cursor.saturating_add(1);
                    continue;
                }
            }
        }
        position += 1;
    }
    values
}

fn unescape_xml(value: &str) -> String {
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#47;", "/")
}
