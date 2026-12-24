//! Cell emission for the xlsx Preserve path (#3265, #4249).
//!
//! A rebuilt cell keeps every attribute the source carried (`s`, `cm`, `vm`,
//! `ph`, unknown namespaced ones) and its qualified element name/prefix. New
//! cells use the worksheet's main prefix. Shared-formula materialization uses
//! the concrete formula-cell builder with a refreshed cache.

use crate::types::CellData;
use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{PassthroughWarning, PassthroughWarningCode};

use super::xlsx_cell_cache::FormulaCache;
use super::xlsx_cell_emit::parse_attributes;
use super::xlsx_shared_strings::SharedStrings;
use super::xlsx_xml::{is_spreadsheet_ns, xml_escape as escape_xml, XmlScanner};

/// What the model asks a cell to store.
pub(super) enum Desired {
    Formula(String),
    Number(f64),
    Bool(bool),
    Text(String),
    Error(String),
    Empty,
}

impl Desired {
    pub(super) fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            _ => None,
        }
    }

    fn type_attr(&self, shared: &SharedStrings) -> Option<&'static str> {
        match self {
            Self::Number(_) | Self::Formula(_) | Self::Empty => None,
            Self::Bool(_) => Some("b"),
            Self::Error(_) => Some("e"),
            Self::Text(_) => Some(if shared.has_table() { "s" } else { "inlineStr" }),
        }
    }
}

/// Mirrors the cell builder's precedence: formula, then typed value, then the
/// display string.
pub(super) fn desired_cell(cell: &CellData) -> Desired {
    if let Some(formula) = &cell.formula {
        let body = formula.strip_prefix('=').unwrap_or(formula);
        return Desired::Formula(body.to_string());
    }
    if let Some(typed) = &cell.typed {
        return match typed {
            CellValue::Number(n) => Desired::Number(*n),
            CellValue::Bool(b) => Desired::Bool(*b),
            CellValue::Text(s) => Desired::Text(s.clone()),
            CellValue::Error(e) => Desired::Error(e.clone()),
            CellValue::Empty => Desired::Empty,
        };
    }
    if let Some(value) = &cell.value {
        if super::xlsx_cell_guard::looks_like_text_identifier(value) {
            return Desired::Text(value.clone());
        }
        if let Ok(n) = value.parse::<f64>() {
            return Desired::Number(n);
        }
        if value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("false") {
            return Desired::Bool(value.eq_ignore_ascii_case("true"));
        }
        return Desired::Text(value.clone());
    }
    Desired::Empty
}

fn xml_escape(s: &str) -> String {
    escape_xml(s, true)
}

/// Opens a `<c>` element with the source's qualified name and attributes, or
/// the worksheet's main prefix for a newly inserted cell.
fn open_cell(source: Option<&str>, reference: &str, prefix: &str, wanted_type: Option<&str>) -> String {
    let mut opening = String::from("<");
    let mut had_type = false;
    if let Some(raw) = source {
        let tag = raw
            .split_once('>')
            .map(|(head, _)| format!("{head}>"))
            .unwrap_or_default();
        let qname = tag
            .strip_prefix('<')
            .and_then(|rest| {
                rest.split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>')
                    .next()
            })
            .filter(|name| !name.is_empty())
            .unwrap_or("c");
        opening.push_str(qname);
        for (name, value) in parse_attributes(&tag) {
            match name {
                "r" => opening.push_str(&format!(r#" r="{reference}""#)),
                "t" => {
                    had_type = true;
                    if let Some(attr) = wanted_type {
                        opening.push_str(&format!(r#" t="{attr}""#));
                    }
                }
                _ => opening.push_str(&format!(r#" {name}="{value}""#)),
            }
        }
    } else {
        opening.push_str(&qualified(prefix, "c"));
        opening.push_str(&format!(r#" r="{reference}""#));
    }
    if !had_type {
        if let Some(attr) = wanted_type {
            opening.push_str(&format!(r#" t="{attr}""#));
        }
    }
    opening
}

fn prefix_of_source(source: Option<&str>) -> String {
    source
        .and_then(|raw| raw.strip_prefix('<'))
        .and_then(|rest| rest.split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>').next())
        .and_then(|qname| qname.split_once(':').map(|(prefix, _)| prefix.to_string()))
        .unwrap_or_default()
}

pub(super) fn qualified(prefix: &str, local: &str) -> String {
    if prefix.is_empty() {
        local.to_string()
    } else {
        format!("{prefix}:{local}")
    }
}

/// Builds the replacement `<c>` element for a cell.
pub(super) fn build_cell(
    source: Option<&str>,
    reference: &str,
    desired: &Desired,
    shared: &mut SharedStrings,
    part: &str,
    warnings: &mut Vec<PassthroughWarning>,
) -> String {
    let prefix = prefix_of_source(source);
    let keep_inline = matches!(desired, Desired::Text(_)) && source_is_inline(source);
    let wanted_type = if keep_inline {
        Some("inlineStr")
    } else {
        desired.type_attr(shared)
    };
    let opening = open_cell(source, reference, &prefix, wanted_type);
    let body = match desired {
        Desired::Formula(formula) => {
            if let Some(raw) = source {
                warn_formula_structure(raw, part, reference, warnings);
            }
            let f = qualified(&prefix, "f");
            format!("<{f}>{}</{f}>", xml_escape(formula))
        }
        Desired::Number(number) => {
            let v = qualified(&prefix, "v");
            format!("<{v}>{number}</{v}>")
        }
        Desired::Bool(flag) => {
            let v = qualified(&prefix, "v");
            format!("<{v}>{}</{v}>", if *flag { 1 } else { 0 })
        }
        Desired::Error(error) => {
            let v = qualified(&prefix, "v");
            format!("<{v}>{}</{v}>", xml_escape(error))
        }
        Desired::Text(text) => {
            if let Some(raw) = source {
                warn_rich_text(raw, part, reference, warnings);
            }
            text_body(text, shared, &prefix, keep_inline)
        }
        Desired::Empty => String::new(),
    };
    finish_cell(opening, body)
}

fn source_is_inline(source: Option<&str>) -> bool {
    let Some(raw) = source else {
        return false;
    };
    let mut scanner = XmlScanner::new(raw);
    let Ok(Some(tag)) = scanner.next_tag() else {
        return false;
    };
    tag.attrs
        .iter()
        .find(|attr| attr.ns.is_none() && attr.local == "t")
        .is_some_and(|attr| attr.value == "inlineStr")
}

/// Builds a concrete (non-shared) formula cell, optionally with a refreshed
/// cached result. Used when splitting/materializing shared-formula survivors.
pub(super) fn build_formula_cell(
    source: Option<&str>,
    reference: &str,
    prefix: &str,
    formula: &str,
    cache: Option<&FormulaCache>,
    part: &str,
    warnings: &mut Vec<PassthroughWarning>,
    warn_structure: bool,
) -> String {
    let source_prefix = prefix_of_source(source);
    let cell_prefix = if source_prefix.is_empty() {
        prefix.to_string()
    } else {
        source_prefix
    };
    let wanted_type = cache.and_then(|entry| entry.type_attr);
    let opening = open_cell(source, reference, &cell_prefix, wanted_type);
    if warn_structure {
        if let Some(raw) = source {
            warn_formula_structure(raw, part, reference, warnings);
        }
    }
    let f = qualified(&cell_prefix, "f");
    let mut body = format!("<{f}>{}</{f}>", xml_escape(formula));
    if let Some(cache) = cache {
        let v = qualified(&cell_prefix, "v");
        body.push_str(&format!("<{v}>{}</{v}>", xml_escape(&cache.text)));
    }
    finish_cell(opening, body)
}

fn finish_cell(mut opening: String, body: String) -> String {
    if body.is_empty() {
        opening.push_str("/>");
        return opening;
    }
    let qname = opening
        .strip_prefix('<')
        .and_then(|rest| rest.split(|c: char| c.is_ascii_whitespace() || c == '/' || c == '>').next())
        .unwrap_or("c")
        .to_string();
    opening.push('>');
    opening.push_str(&body);
    opening.push_str("</");
    opening.push_str(&qname);
    opening.push('>');
    opening
}

/// Builds a fresh cell with an explicit worksheet prefix (new row/cell).
pub(super) fn build_new_cell(
    prefix: &str,
    reference: &str,
    desired: &Desired,
    shared: &mut SharedStrings,
) -> String {
    let wanted_type = desired.type_attr(shared);
    let opening = open_cell(None, reference, prefix, wanted_type);
    let body = match desired {
        Desired::Formula(formula) => {
            let f = qualified(prefix, "f");
            format!("<{f}>{}</{f}>", xml_escape(formula))
        }
        Desired::Number(number) => {
            let v = qualified(prefix, "v");
            format!("<{v}>{number}</{v}>")
        }
        Desired::Bool(flag) => {
            let v = qualified(prefix, "v");
            format!("<{v}>{}</{v}>", if *flag { 1 } else { 0 })
        }
        Desired::Error(error) => {
            let v = qualified(prefix, "v");
            format!("<{v}>{}</{v}>", xml_escape(error))
        }
        Desired::Text(text) => text_body(text, shared, prefix, false),
        Desired::Empty => String::new(),
    };
    finish_cell(opening, body)
}

/// The inline/shared body of a text cell.
fn text_body(text: &str, shared: &mut SharedStrings, prefix: &str, force_inline: bool) -> String {
    let index = if force_inline {
        None
    } else {
        shared.lookup_or_append(text)
    };
    match index {
        Some(index) => {
            let v = qualified(prefix, "v");
            format!("<{v}>{index}</{v}>")
        }
        None => {
            let is = qualified(prefix, "is");
            let t = qualified(prefix, "t");
            format!(
                r#"<{is}><{t} xml:space="preserve">{}</{t}></{is}>"#,
                xml_escape(text)
            )
        }
    }
}

fn warn_rich_text(
    source: &str,
    part: &str,
    reference: &str,
    warnings: &mut Vec<PassthroughWarning>,
) {
    let Some(is) = child_is(source) else {
        return;
    };
    if !is.contains("<r") || !is.contains("rPr") {
        return;
    }
    warnings.push(PassthroughWarning {
        code: PassthroughWarningCode::RichTextFlattened,
        part: part.to_string(),
        reference: reference.to_string(),
        detail: "inline rich text is not modelled; the edited cell keeps the flattened text only"
            .to_string(),
    });
}

fn warn_formula_structure(
    source: &str,
    part: &str,
    reference: &str,
    warnings: &mut Vec<PassthroughWarning>,
) {
    let Some(formula) = child_formula_tag(source) else {
        return;
    };
    let structural = ["shared", "array", "dataTable"]
        .iter()
        .any(|kind| formula.contains(&format!("t=\"{kind}\"")));
    if !structural {
        return;
    }
    warnings.push(PassthroughWarning {
        code: PassthroughWarningCode::FormulaStructureLost,
        part: part.to_string(),
        reference: reference.to_string(),
        detail: "the edited formula replaced a shared/array/data-table formula; its structure attributes were not carried over"
            .to_string(),
    });
}

fn child_is(element: &str) -> Option<&str> {
    let mut scanner = XmlScanner::new(element);
    loop {
        let tag = scanner.next_tag().ok()??;
        if tag.closing || tag.local != "is" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        if tag.self_closing {
            return Some("");
        }
        let body_start = tag.end;
        loop {
            let close = scanner.next_tag().ok()??;
            if close.closing && close.local == "is" {
                return Some(&element[body_start..close.start]);
            }
        }
    }
}

fn child_formula_tag(element: &str) -> Option<&str> {
    let mut scanner = XmlScanner::new(element);
    loop {
        let tag = scanner.next_tag().ok()??;
        if tag.closing || tag.local != "f" || !is_spreadsheet_ns(tag.ns.as_deref()) {
            continue;
        }
        return Some(&element[tag.start..tag.end]);
    }
}
