//! Cached formula-result maintenance for the XLSX preserve path (#4252).
//!
//! When an input edit changes a dependent formula cell, the formula itself
//! stays byte-identical while its cached `<v>` result is refreshed (or removed
//! when there is no known result). That keeps shared-formula groups intact and
//! prevents Excel or another reader from showing a plausible stale number.

use crate::types::CellData;
use botsheet_core::engine::value::CellValue;

use super::xlsx_xml::{is_spreadsheet_ns, xml_escape, xml_unescape, XmlScanner};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FormulaCache {
    pub(crate) type_attr: Option<&'static str>,
    pub(crate) text: String,
}

pub(crate) fn formula_cache_from_cell(cell: &CellData) -> Option<FormulaCache> {
    if let Some(typed) = &cell.typed {
        return match typed {
            CellValue::Number(number) if number.is_finite() => Some(FormulaCache {
                type_attr: None,
                text: format_number(*number),
            }),
            CellValue::Number(_) => None,
            CellValue::Bool(flag) => Some(FormulaCache {
                type_attr: Some("b"),
                text: if *flag { "1" } else { "0" }.to_string(),
            }),
            CellValue::Error(error) => Some(FormulaCache {
                type_attr: Some("e"),
                text: error.clone(),
            }),
            CellValue::Text(text) => Some(FormulaCache {
                type_attr: Some("str"),
                text: text.clone(),
            }),
            CellValue::Empty => None,
        };
    }
    let value = cell.value.as_deref()?.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(number) = value.parse::<f64>() {
        if number.is_finite() {
            return Some(FormulaCache {
                type_attr: None,
                text: format_number(number),
            });
        }
    }
    if value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false") {
        return Some(FormulaCache {
            type_attr: Some("b"),
            text: if value.eq_ignore_ascii_case("true") {
                "1"
            } else {
                "0"
            }
            .to_string(),
        });
    }
    Some(FormulaCache {
        type_attr: Some("str"),
        text: cell.value.clone().unwrap_or_default(),
    })
}

/// Reads the cached result and formula result type from a source cell fragment.
/// Used when a shared-formula survivor has no model entry and is materialized
/// without losing a usable cached value.
pub(crate) fn formula_cache_from_source(raw: &str) -> Option<FormulaCache> {
    let mut scanner = XmlScanner::new(raw);
    let mut seen_cell = false;
    let mut type_attr: Option<&'static str> = None;
    let mut value: Option<String> = None;
    let mut pending_v: Option<usize> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !seen_cell {
            if !tag.closing {
                seen_cell = true;
                let source_type = tag
                    .attrs
                    .iter()
                    .find(|attr| attr.ns.is_none() && attr.local == "t")
                    .map(|attr| attr.value.trim());
                type_attr = match source_type {
                    Some("b") => Some("b"),
                    Some("e") => Some("e"),
                    Some("str") | Some("s") | Some("inlineStr") => Some("str"),
                    _ => None,
                };
            }
            continue;
        }
        if tag.local != "v" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending_v.take() {
                if start <= tag.start {
                    value = Some(xml_unescape(&raw[start..tag.start]));
                }
            }
        } else if tag.self_closing {
            value = Some(String::new());
        } else {
            pending_v = Some(tag.end);
        }
    }
    let text = value?;
    if text.is_empty() && type_attr.is_none() {
        return None;
    }
    Some(FormulaCache { type_attr, text })
}

fn format_number(number: f64) -> String {
    if number == 0.0 {
        return "0".to_string();
    }
    if number.fract() == 0.0 && number.abs() < 9_007_199_254_740_992.0 {
        return format!("{}", number as i64);
    }
    number.to_string()
}

pub(crate) fn formula_cache_matches(raw: &str, cache: Option<&FormulaCache>) -> bool {
    let mut scanner = XmlScanner::new(raw);
    let mut seen_cell = false;
    let mut source_type: Option<String> = None;
    let mut value: Option<String> = None;
    let mut pending_v: Option<usize> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !seen_cell {
            if !tag.closing {
                seen_cell = true;
                source_type = tag
                    .attrs
                    .iter()
                    .find(|attr| attr.ns.is_none() && attr.local == "t")
                    .map(|attr| attr.value.trim().to_string());
            }
            continue;
        }
        if tag.local != "v" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.closing {
            if let Some(start) = pending_v.take() {
                if start <= tag.start {
                    value = Some(xml_unescape(&raw[start..tag.start]));
                }
            }
        } else if tag.self_closing {
            value = Some(String::new());
        } else {
            pending_v = Some(tag.end);
        }
    }
    let source_value = value.filter(|text| !text.is_empty());
    match cache {
        None => source_value.is_none(),
        Some(cache) => {
            if source_value.as_deref() != Some(cache.text.as_str()) {
                return false;
            }
            match (source_type.as_deref(), cache.type_attr) {
                (None, None) | (Some("n"), None) => true,
                // Legacy formula cells may carry a string cache without `t="str"`.
                (None, Some("str")) => true,
                (Some(source), Some(expected)) => source == expected,
                _ => false,
            }
        }
    }
}

/// Refreshes `<v>`/`t` on an existing formula cell while preserving its `<f>`
/// element and every other attribute byte-for-byte whenever possible.
pub(crate) fn refresh_formula_cache(source_raw: &str, cache: Option<&FormulaCache>) -> String {
    let mut scanner = XmlScanner::new(source_raw);
    let mut opening: Option<super::xlsx_xml::XmlTag> = None;
    let mut cell_prefix = String::new();
    let mut v_span: Option<(usize, usize, String)> = None;
    let mut v_open: Option<(usize, String)> = None;
    let mut f_end: Option<usize> = None;
    loop {
        let tag = match scanner.next_tag() {
            Ok(Some(tag)) => tag,
            Ok(None) | Err(_) => break,
        };
        if opening.is_none() && !tag.closing {
            cell_prefix = tag.prefix.clone();
            opening = Some(tag);
            continue;
        }
        if tag.local == "f" && is_spreadsheet_ns(tag.ns.as_deref()) {
            if tag.closing || tag.self_closing {
                f_end = Some(tag.end);
            }
            continue;
        }
        if tag.local != "v" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.closing {
            if let Some((start, qname)) = v_open.take() {
                v_span = Some((start, tag.end, qname));
            }
        } else if tag.self_closing {
            v_span = Some((tag.start, tag.end, tag.qname.clone()));
        } else {
            v_open = Some((tag.start, tag.qname.clone()));
        }
    }
    let Some(opening) = opening else {
        return source_raw.to_string();
    };
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let existing_type = opening
        .attrs
        .iter()
        .find(|attr| attr.ns.is_none() && attr.local == "t")
        .cloned();
    match (existing_type.as_ref(), cache.and_then(|entry| entry.type_attr)) {
        (Some(attr), Some(expected)) if attr.value != expected => {
            edits.push((attr.value_start, attr.value_end, expected.to_string()));
        }
        (Some(attr), None) => {
            let start = source_raw[..attr.start]
                .rfind(char::is_whitespace)
                .unwrap_or(attr.start);
            edits.push((start, attr.end, String::new()));
        }
        (None, Some(expected)) => {
            let insert = if opening.self_closing {
                opening.end - 2
            } else {
                opening.end - 1
            };
            edits.push((insert, insert, format!(r#" t="{expected}""#)));
        }
        _ => {}
    }
    match cache {
        Some(cache) => {
            let qname = v_span
                .as_ref()
                .map(|(_, _, qname)| qname.clone())
                .unwrap_or_else(|| qualified(&cell_prefix, "v"));
            let replacement = format!("<{qname}>{}</{qname}>", xml_escape(&cache.text, false));
            if let Some((start, end, _)) = v_span {
                edits.push((start, end, replacement));
            } else {
                let insert = f_end.unwrap_or(opening.end);
                edits.push((insert, insert, replacement));
            }
        }
        None => {
            if let Some((start, end, _)) = v_span {
                edits.push((start, end, String::new()));
            }
        }
    }
    apply_edits(source_raw, edits)
}

fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    }
}

fn apply_edits(source: &str, mut edits: Vec<(usize, usize, String)>) -> String {
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = source.to_string();
    for (start, end, replacement) in edits {
        if start <= end && end <= out.len() {
            out.replace_range(start..end, &replacement);
        }
    }
    out
}
