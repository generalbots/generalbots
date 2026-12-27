//! Attribute normalization and legacy-style checks for #4210 table parsing.

use crate::storage_core::decode_html_entities;

const LEGACY_TABLE_STYLE: &str = "border-collapse:collapse;width:100%";
const LEGACY_CELL_STYLE: &str =
    "border:1pxsolid#ccc;overflow-wrap:anywhere;padding:8px;vertical-align:top";

/// Editor-only transient attributes that never represent a saved table edit.
const IGNORED_ATTRS: &[&str] = &[
    "contenteditable",
    "data-docs-table-action",
    "data-docs-tables-id",
];

/// Cell attributes that define structure/merges rather than visual style.
pub(super) const CELL_STRUCTURE_ATTRS: &[&str] = &[
    "colspan",
    "rowspan",
    "data-grid-col",
    "data-grid-span",
    "data-rowspan",
    "data-tbl-header",
    "data-vmerge",
    "data-vmerge-continue",
    "scope",
];

pub(super) fn table_attrs_unsupported(attrs: &[(String, String)]) -> bool {
    attrs.iter().any(|(name, value)| match name.as_str() {
        "class" => value
            .split_whitespace()
            .any(|class| class != "docs-table"),
        "style" => {
            let style = normalize_css(value);
            !style.is_empty() && style != LEGACY_TABLE_STYLE
        }
        "data-docs-tables-id" | "data-docx-tbl-style" | "data-docx-table-style" => false,
        _ => true,
    })
}

pub(super) fn cell_attrs_unsupported(attrs: &[(String, String)]) -> (bool, bool) {
    let mut style = false;
    let mut structure = false;
    for (name, value) in attrs {
        match name.as_str() {
            "style" => {
                let normalized = normalize_css(value);
                if !normalized.is_empty() && normalized != LEGACY_CELL_STYLE {
                    style = true;
                }
            }
            "class" => {
                if !value.trim().is_empty() {
                    style = true;
                }
            }
            "colspan" | "rowspan" => {
                let value = value.trim();
                if !value.is_empty() && value != "1" && value != "0" {
                    structure = true;
                }
            }
            "scope" => {
                if !value.trim().is_empty() {
                    structure = true;
                }
            }
            "data-docs-tables-id" => {}
            _ => style = true,
        }
    }
    (style, structure)
}

pub(super) fn normalized_attrs(attrs: &[(String, String)], skip: &[&str]) -> String {
    let mut declarations: Vec<String> = Vec::new();
    for (name, value) in attrs {
        if IGNORED_ATTRS.contains(&name.as_str()) || skip.contains(&name.as_str()) {
            continue;
        }
        let value = value.trim();
        let (name, value) = if name == "style" {
            let normalized = normalize_css(value);
            if normalized.is_empty() {
                continue;
            }
            (name.clone(), normalized)
        } else if name == "class" {
            let mut classes: Vec<&str> = value.split_whitespace().collect();
            classes.sort_unstable();
            classes.dedup();
            if classes.is_empty() {
                continue;
            }
            (name.clone(), classes.join(" "))
        } else {
            (name.clone(), value.to_string())
        };
        declarations.push(format!("{name}={value}"));
    }
    declarations.sort();
    declarations.join(";")
}

pub(super) fn cell_structure_signature(attrs: &[(String, String)]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (name, value) in attrs {
        if !CELL_STRUCTURE_ATTRS.contains(&name.as_str()) {
            continue;
        }
        let value = value.trim();
        if value.is_empty() {
            continue;
        }
        if matches!(name.as_str(), "colspan" | "rowspan") && matches!(value, "0" | "1") {
            continue;
        }
        parts.push(format!("{name}={value}"));
    }
    parts.sort();
    parts.join(";")
}

fn normalize_css(value: &str) -> String {
    let mut declarations: Vec<String> = value
        .split(';')
        .map(|declaration| {
            declaration
                .split_whitespace()
                .collect::<String>()
                .to_ascii_lowercase()
        })
        .filter(|declaration| !declaration.is_empty())
        .collect();
    declarations.sort();
    declarations.join(";")
}

pub(super) fn parse_attrs(body: &str) -> Vec<(String, String)> {
    if body.starts_with('/') {
        return Vec::new();
    }
    let mut attrs = Vec::new();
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
        if name_start == pos {
            pos += 1;
            continue;
        }
        let name = body[name_start..pos].to_ascii_lowercase();
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let mut value = String::new();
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
                value = decode_html_entities(&body[value_start..pos]);
                if pos < bytes.len() {
                    pos += 1;
                }
            } else {
                let value_start = pos;
                while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                value = decode_html_entities(body[value_start..pos].trim_end_matches('/'));
            }
        }
        attrs.push((name, value));
    }
    attrs
}
