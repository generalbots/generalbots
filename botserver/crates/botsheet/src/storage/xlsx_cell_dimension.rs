//! Worksheet `<dimension>` expansion for inserted cells/rows (#4249).

use crate::types::Worksheet;

use super::xlsx_cell_emit::parse_cell_key;
use super::xlsx_cell_scan::parse_reference;
use super::xlsx_xml::{is_spreadsheet_ns, XmlScanner};

pub(crate) fn expand_dimension(xml: &str, worksheet: &Worksheet) -> Result<String, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut dimension = None;
    while let Some(tag) = scanner.next_tag()? {
        if !tag.closing && tag.local == "dimension" && is_spreadsheet_ns(tag.ns.as_deref()) {
            dimension = Some(tag);
            break;
        }
    }
    let Some(tag) = dimension else {
        return Ok(xml.to_string());
    };
    let Some(attr) = tag
        .attrs
        .iter()
        .find(|attr| attr.ns.is_none() && attr.local == "ref")
    else {
        return Ok(xml.to_string());
    };
    let Some((mut min_row, mut max_row, mut min_col, mut max_col)) =
        parse_dimension(&attr.value)
    else {
        return Ok(xml.to_string());
    };
    let original = (min_row, max_row, min_col, max_col);
    for key in worksheet.data.keys() {
        let Ok((row, col)) = parse_cell_key(key) else {
            continue;
        };
        min_row = min_row.min(row);
        max_row = max_row.max(row);
        min_col = min_col.min(col);
        max_col = max_col.max(col);
    }
    if original == (min_row, max_row, min_col, max_col) {
        return Ok(xml.to_string());
    }
    let start = format!(
        "{}{}",
        super::xlsx_write::get_col_letter(min_col + 1),
        min_row + 1
    );
    let end = format!(
        "{}{}",
        super::xlsx_write::get_col_letter(max_col + 1),
        max_row + 1
    );
    let replacement = if start == end {
        start
    } else {
        format!("{start}:{end}")
    };
    let mut out = xml.to_string();
    out.replace_range(attr.value_start..attr.value_end, &replacement);
    Ok(out)
}

fn parse_dimension(reference: &str) -> Option<(u32, u32, u32, u32)> {
    let mut parts = reference.split(':');
    let first = parse_reference(parts.next()?)?;
    let second = match parts.next() {
        Some(text) => parse_reference(text)?,
        None => first,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((
        first.0.min(second.0),
        first.0.max(second.0),
        first.1.min(second.1),
        first.1.max(second.1),
    ))
}
