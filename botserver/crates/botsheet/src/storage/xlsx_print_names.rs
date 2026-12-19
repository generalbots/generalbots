//! Print-area and repeated-title defined names (#4264).
//!
//! Excel scopes `_xlnm.Print_Area` and `_xlnm.Print_Titles` with a
//! `localSheetId` attribute and qualifies every range with the sheet name.
//! Quoted sheet names may contain commas, `!` and doubled apostrophes, so a
//! naive `split(',')` turns one definition into fabricated areas and can turn
//! a range fragment into a fake column title. The raw workbook XML is parsed
//! here because umya attaches sheet-scoped names to the worksheet rather than
//! the workbook and drops mixed row/column title parts while normalizing.

use super::xlsx_xml::{is_spreadsheet_ns, is_spreadsheet_tag, plain_attr, xml_unescape, XmlScanner};
use std::collections::HashMap;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PrintTitleRanges {
    pub rows: Option<String>,
    pub columns: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct PrintDefinitions {
    pub areas: HashMap<usize, Vec<String>>,
    pub titles: HashMap<usize, PrintTitleRanges>,
}

/// Reads `_xlnm.Print_Area` and `_xlnm.Print_Titles` from `xl/workbook.xml`,
/// keyed by the 0-based worksheet index. `localSheetId` owns the scope; a
/// workbook-level definition falls back to the sheet named in its address.
pub(crate) fn extract_print_definitions(
    workbook_xml: &str,
    sheet_names: &[String],
) -> PrintDefinitions {
    let mut definitions = PrintDefinitions::default();
    let mut scanner = XmlScanner::new(workbook_xml);
    let mut open: Option<(usize, String, Option<usize>)> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if is_spreadsheet_tag(&tag, "definedName") {
            if tag.self_closing {
                continue;
            }
            let name = plain_attr(&tag, "name").unwrap_or_default().to_string();
            let local = plain_attr(&tag, "localSheetId")
                .and_then(|value| value.trim().parse::<usize>().ok());
            open = Some((tag.end, name, local));
        } else if tag.closing
            && tag.local == "definedName"
            && is_spreadsheet_ns(tag.ns.as_deref())
        {
            match open.take() {
                Some((start, name, local)) if start <= tag.start => {
                    let value = xml_unescape(&workbook_xml[start..tag.start]);
                    apply_defined_name(&name, local, &value, sheet_names, &mut definitions);
                }
                _ => {}
            }
        }
    }
    definitions
}

fn apply_defined_name(
    name: &str,
    local_sheet: Option<usize>,
    address: &str,
    sheet_names: &[String],
    definitions: &mut PrintDefinitions,
) {
    let is_areas = name.eq_ignore_ascii_case("_xlnm.Print_Area");
    let is_titles = name.eq_ignore_ascii_case("_xlnm.Print_Titles");
    if !is_areas && !is_titles {
        return;
    }
    let Some(sheet_index) = resolve_sheet(local_sheet, address, sheet_names) else {
        return;
    };
    if is_areas {
        let mut areas = Vec::new();
        for part in split_defined_union(address) {
            let range = normalized_range(part);
            if !range.is_empty() {
                areas.push(range);
            }
        }
        if !areas.is_empty() {
            definitions
                .areas
                .entry(sheet_index)
                .or_default()
                .extend(areas);
        }
        return;
    }

    let mut rows: Option<String> = None;
    let mut columns: Option<String> = None;
    for part in split_defined_union(address) {
        let range = normalized_range(part);
        if range.is_empty() {
            continue;
        }
        // Row spans are all digits ("1:2"); column spans contain letters ("A:C").
        if range.chars().any(|c| c.is_ascii_alphabetic()) {
            columns = Some(join_range(columns.take(), &range));
        } else {
            rows = Some(join_range(rows.take(), &range));
        }
    }
    if rows.is_some() || columns.is_some() {
        let titles = definitions.titles.entry(sheet_index).or_default();
        if let Some(range) = rows {
            titles.rows = Some(join_range(titles.rows.take(), &range));
        }
        if let Some(range) = columns {
            titles.columns = Some(join_range(titles.columns.take(), &range));
        }
    }
}

fn resolve_sheet(
    local_sheet: Option<usize>,
    address: &str,
    sheet_names: &[String],
) -> Option<usize> {
    if let Some(index) = local_sheet {
        return Some(index);
    }
    let first = split_defined_union(address)
        .into_iter()
        .find(|part| !part.trim().is_empty())?;
    let name = sheet_name_before_bang(first)?;
    sheet_names
        .iter()
        .position(|sheet| sheet.eq_ignore_ascii_case(name.as_str()))
}

fn normalized_range(part: &str) -> String {
    strip_defined_name_sheet(part).trim().replace('$', "")
}

fn join_range(existing: Option<String>, range: &str) -> String {
    match existing {
        Some(existing) if !existing.is_empty() => format!("{existing},{range}"),
        _ => range.to_string(),
    }
}

/// Splits a defined-name union on commas outside quoted sheet names. A quoted
/// sheet name may contain commas and doubled apostrophes (#4264).
pub(crate) fn split_defined_union(address: &str) -> Vec<&str> {
    let bytes = address.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut quoted = false;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\'' {
            if quoted && bytes.get(index + 1) == Some(&b'\'') {
                index += 2;
                continue;
            }
            quoted = !quoted;
        } else if byte == b',' && !quoted {
            parts.push(&address[start..index]);
            start = index + 1;
        }
        index += 1;
    }
    parts.push(&address[start..]);
    parts
}

/// Returns the part after the `!` that separates a (possibly quoted) sheet
/// name from its A1 range; a `!` inside a quoted sheet name is ignored.
pub(crate) fn strip_defined_name_sheet(part: &str) -> &str {
    let bytes = part.as_bytes();
    let mut quoted = false;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\'' {
            if quoted && bytes.get(index + 1) == Some(&b'\'') {
                index += 2;
                continue;
            }
            quoted = !quoted;
        } else if byte == b'!' && !quoted {
            return &part[index + 1..];
        }
        index += 1;
    }
    part
}

fn sheet_name_before_bang(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let mut quoted = false;
    let mut index = 0usize;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte == b'\'' {
            if quoted && bytes.get(index + 1) == Some(&b'\'') {
                index += 2;
                continue;
            }
            quoted = !quoted;
        } else if byte == b'!' && !quoted {
            let raw = part[..index].trim();
            if raw.len() >= 2 && raw.starts_with('\'') && raw.ends_with('\'') {
                return Some(raw[1..raw.len() - 1].replace("''", "'"));
            }
            return Some(raw.to_string());
        }
        index += 1;
    }
    None
}
