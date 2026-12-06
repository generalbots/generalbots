//! Cell emission for the xlsx Preserve path (#3265).
//!
//! A rebuilt cell keeps every attribute the source carried (`s`, `cm`, `vm`,
//! `ph`, unknown namespaced ones) and only replaces `r`/`t` plus the body. New
//! cells are emitted in the same shape the old builder used. Rows that receive
//! a new cell are rewritten — the cells they already held are copied verbatim.

use crate::types::CellData;
use botsheet_core::engine::value::CellValue;
use botsheet_core::types::{PassthroughWarning, PassthroughWarningCode};

use super::xlsx_shared_strings::SharedStrings;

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
    /// The `t` attribute the cell needs, `None` for numeric/empty cells.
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

/// Builds the replacement `<c>` element for a cell.
///
/// `source` is the original element (when the cell already existed): its opening
/// tag supplies the attribute set, so `s`, `cm`, `vm`, `ph` and any unknown
/// attribute survive the rewrite.
pub(super) fn build_cell(
    source: Option<&str>,
    reference: &str,
    desired: &Desired,
    shared: &mut SharedStrings,
    part: &str,
    warnings: &mut Vec<PassthroughWarning>,
) -> String {
    let wanted_type = desired.type_attr(shared);
    let mut opening = String::from("<c");
    let mut had_type = false;
    if let Some(raw) = source {
        let tag = raw
            .split_once('>')
            .map(|(head, _)| format!("{head}>"))
            .unwrap_or_default();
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
        opening.push_str(&format!(r#" r="{reference}""#));
    }
    if !had_type {
        if let Some(attr) = wanted_type {
            opening.push_str(&format!(r#" t="{attr}""#));
        }
    }

    let body = match desired {
        Desired::Formula(formula) => {
            if let Some(raw) = source {
                warn_formula_structure(raw, part, reference, warnings);
            }
            format!("<f>{}</f>", xml_escape(formula))
        }
        Desired::Number(number) => format!("<v>{number}</v>"),
        Desired::Bool(flag) => format!("<v>{}</v>", if *flag { 1 } else { 0 }),
        Desired::Error(error) => format!("<v>{}</v>", xml_escape(error)),
        Desired::Text(text) => {
            if let Some(raw) = source {
                warn_rich_text(raw, part, reference, warnings);
            }
            text_body(text, shared)
        }
        Desired::Empty => String::new(),
    };

    if body.is_empty() {
        opening.push_str("/>");
        opening
    } else {
        opening.push('>');
        opening.push_str(&body);
        opening.push_str("</c>");
        opening
    }
}

/// The inline/shared body of a text cell.
fn text_body(text: &str, shared: &mut SharedStrings) -> String {
    match shared.lookup_or_append(text) {
        Some(index) => format!("<v>{index}</v>"),
        None => format!(
            r#"<is><t xml:space="preserve">{}</t></is>"#,
            xml_escape(text)
        ),
    }
}

/// Warns when an edited inline rich-text cell loses its runs: the model keeps
/// the flattened text only (#3193).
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

/// Warns when a changed formula replaces a shared/array/data-table formula, so
/// its structure attributes (`t`, `si`, `ref`) cannot be carried over.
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

/// The `<is>` body of a cell element, when it has one.
fn child_is(element: &str) -> Option<&str> {
    let start = element.find("<is")?;
    let end = tag_end(element, start).ok()?;
    if element[start..=end].ends_with("/>") {
        return Some("");
    }
    let close = element[end + 1..].find("</is>")? + end + 1;
    Some(&element[end + 1..close])
}

/// The opening `<f …>` tag of a cell element, when it has one.
fn child_formula_tag(element: &str) -> Option<&str> {
    let start = element.find("<f")?;
    let end = tag_end(element, start).ok()?;
    Some(&element[start..=end])
}

/// Byte offset of the `>` that closes the tag starting at `start`.
pub(super) fn tag_end(xml: &str, start: usize) -> Result<usize, String> {
    let bytes = xml.as_bytes();
    let mut quote: Option<u8> = None;
    let mut index = start;
    while index < bytes.len() {
        let byte = bytes[index];
        match quote {
            Some(open) if byte == open => quote = None,
            Some(_) => {}
            None if byte == b'"' || byte == b'\'' => quote = Some(byte),
            None if byte == b'>' => return Ok(index),
            None => {}
        }
        index += 1;
    }
    Err("worksheet XML has an unterminated tag".to_string())
}

/// True when `rest` starts with `<name` followed by an attribute boundary.
pub(super) fn starts_tag(rest: &str, name: &str) -> bool {
    let Some(tail) = rest.strip_prefix('<') else {
        return false;
    };
    let Some(after) = tail.strip_prefix(name) else {
        return false;
    };
    after
        .chars()
        .next()
        .map_or(true, |c| c.is_ascii_whitespace() || c == '>' || c == '/')
}

/// Parses `name="value"` pairs of an opening tag, preserving document order.
pub(super) fn parse_attributes(opening: &str) -> Vec<(&str, &str)> {
    let bytes = opening.as_bytes();
    let mut out = Vec::new();
    let mut index = 1usize;
    while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>' {
        index += 1;
    }
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] == b'>' || bytes[index] == b'/' {
            break;
        }
        let name_start = index;
        while index < bytes.len()
            && bytes[index] != b'='
            && !bytes[index].is_ascii_whitespace()
            && bytes[index] != b'>'
        {
            index += 1;
        }
        let name = &opening[name_start..index];
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index < bytes.len() && bytes[index] == b'=' {
            index += 1;
        }
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let value = if index < bytes.len() && (bytes[index] == b'"' || bytes[index] == b'\'') {
            let quote = bytes[index];
            index += 1;
            let value_start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            let value = &opening[value_start..index.min(opening.len())];
            if index < bytes.len() {
                index += 1;
            }
            value
        } else {
            let value_start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'>'
            {
                index += 1;
            }
            &opening[value_start..index]
        };
        if !name.is_empty() {
            out.push((name, value));
        }
    }
    out
}

/// Reads the value of `name` from an opening tag.
pub(super) fn attribute<'a>(opening: &'a str, name: &str) -> Option<&'a str> {
    parse_attributes(opening)
        .into_iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
}

/// Escapes the entities an XML text node/attribute needs.
pub(super) fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Decodes the entities `xml_escape` produces (and Excel's own) — named ones
/// first, `&amp;` last, then numeric character references (`&#234;`, `&#xEA;`)
/// as Excel/openpyxl write non-ASCII text.
pub(super) fn xml_unescape(s: &str) -> String {
    let named = s
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    decode_numeric_references(&named)
}

/// Expands `&#NNN;` / `&#xHH;` character references, leaving unknown ones as-is.
fn decode_numeric_references(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("&#") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find(';') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let body = &after[..end];
        let decoded = if let Some(hex) = body.strip_prefix(['x', 'X']) {
            u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
        } else {
            body.parse::<u32>().ok().and_then(char::from_u32)
        };
        match decoded {
            Some(character) => out.push(character),
            None => out.push_str(&rest[start..start + 2 + end + 1]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Parses a `"row,col"` model key (0-based, the grid's convention).
pub(super) fn parse_cell_key(key: &str) -> Result<(u32, u32), String> {
    let (row, col) = key
        .split_once(',')
        .ok_or_else(|| format!("bad cell key {key}"))?;
    let row = row
        .parse::<u32>()
        .map_err(|_| format!("bad row in {key}"))?;
    let col = col
        .parse::<u32>()
        .map_err(|_| format!("bad col in {key}"))?;
    Ok((row, col))
}
