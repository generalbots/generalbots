//! #4842 — read, patch and reparse embedded `.xlsx` workbook parts.
//!
//! Only the planned worksheet cells are rewritten; every other workbook part
//! (unknown relationships, styles, shared strings, other sheets) and every
//! other package part is copied byte for byte. The updated workbook must
//! reparse with exactly the planned cell values and no other cell changes
//! before it can be published.

use std::collections::{BTreeMap, BTreeSet};

use crate::ooxml::package::{part_names, read_part_bytes};
use crate::ooxml::xml::{attr_any_local, Document};

use super::chart_binding::{
    canonical_cell_reference, ChartBindingWorkbook, ChartCellEdit,
};
use super::graph_parts::relationships;

pub(super) struct ParsedSheet {
    pub(super) cells: BTreeMap<String, Option<f64>>,
}

pub(super) struct EmbeddedWorkbook {
    pub(super) part: String,
    pub(super) bytes: Vec<u8>,
    /// Sheet name -> worksheet part inside the embedded workbook.
    pub(super) sheets: BTreeMap<String, String>,
    pub(super) parsed: BTreeMap<String, ParsedSheet>,
}

impl EmbeddedWorkbook {
    pub(super) fn binding_input(&self) -> ChartBindingWorkbook {
        ChartBindingWorkbook {
            sheets: self
                .parsed
                .iter()
                .map(|(sheet, parsed)| (sheet.clone(), parsed.cells.clone()))
                .collect(),
        }
    }
}

pub(super) fn load_embedded_workbook(
    package: &[u8],
    part: &str,
) -> Result<EmbeddedWorkbook, String> {
    let bytes = read_part_bytes(package, part)
        .map_err(|error| format!("could not read embedded workbook {part}: {error}"))?
        .ok_or_else(|| format!("embedded workbook part {part} is missing"))?;
    parse_embedded_workbook(part.to_string(), bytes)
}

pub(super) fn parse_embedded_workbook(
    part: String,
    bytes: Vec<u8>,
) -> Result<EmbeddedWorkbook, String> {
    let workbook_bytes = read_part_bytes(&bytes, "xl/workbook.xml")
        .map_err(|error| format!("could not read xl/workbook.xml in {part}: {error}"))?
        .ok_or_else(|| format!("embedded workbook {part} has no xl/workbook.xml"))?;
    let workbook_xml = String::from_utf8(workbook_bytes)
        .map_err(|_| format!("xl/workbook.xml in {part} is not UTF-8"))?;
    let document = Document::parse(&workbook_xml)
        .map_err(|error| format!("xl/workbook.xml in {part} is not valid XML: {error}"))?;
    let rels = relationships(&bytes, "xl/workbook.xml")
        .map_err(|_| format!("xl/workbook.xml.rels in {part} is invalid"))?;
    let mut sheets: BTreeMap<String, String> = BTreeMap::new();
    for element in &document.elements {
        if element.local != "sheet" {
            continue;
        }
        let Some(name) = attr_any_local(element, "name") else {
            continue;
        };
        let Some(rel_id) = attr_any_local(element, "id") else {
            continue;
        };
        let Some(rel) = rels.get(rel_id) else {
            continue;
        };
        if rel.external {
            continue;
        }
        let Some(target) = rel.target.as_deref() else {
            continue;
        };
        if sheets.insert(name.to_string(), target.to_string()).is_some() {
            return Err(format!("embedded workbook {part} has duplicate sheet name '{name}'"));
        }
    }
    if sheets.is_empty() {
        return Err(format!("embedded workbook {part} has no worksheets"));
    }
    let mut parsed = BTreeMap::new();
    for (sheet_name, sheet_part) in &sheets {
        let sheet_bytes = read_part_bytes(&bytes, sheet_part)
            .map_err(|error| format!("could not read {sheet_part} in {part}: {error}"))?
            .ok_or_else(|| format!("worksheet part {sheet_part} is missing from {part}"))?;
        let sheet_xml = String::from_utf8(sheet_bytes)
            .map_err(|_| format!("worksheet part {sheet_part} in {part} is not UTF-8"))?;
        let sheet = parse_sheet_cells(&sheet_xml, sheet_part)?;
        parsed.insert(sheet_name.clone(), sheet);
    }
    Ok(EmbeddedWorkbook {
        part,
        bytes,
        sheets,
        parsed,
    })
}

fn parse_sheet_cells(xml: &str, sheet_part: &str) -> Result<ParsedSheet, String> {
    let document = Document::parse(xml)
        .map_err(|error| format!("worksheet {sheet_part} is not valid XML: {error}"))?;
    let mut cells: BTreeMap<String, Option<f64>> = BTreeMap::new();
    for (index, element) in document.elements.iter().enumerate() {
        if element.local != "c" {
            continue;
        }
        let Some(raw_reference) = attr_any_local(element, "r") else {
            continue;
        };
        let Some(cell) = canonical_cell_reference(raw_reference) else {
            continue;
        };
        let descendants = document.descendants(index);
        // Formula cells keep their `<f>` verbatim; their cached numeric `<v>`
        // is still the cell's current value for chart binding verification
        // (#4188). Formulas without a cached finite number remain unverifiable.
        let has_formula = descendants.iter().any(|(_, child)| child.local == "f");
        let is_numeric_type = matches!(attr_any_local(element, "t"), None | Some("n"));
        let value = if has_formula && !is_numeric_type {
            None
        } else {
            descendants
                .iter()
                .find(|(_, child)| child.local == "v")
                .and_then(|(_, child)| {
                    if child.self_closing {
                        return None;
                    }
                    let close = child.close_start?;
                    let raw = xml.get(child.open_end..close)?;
                    raw.trim().parse::<f64>().ok().filter(|value| value.is_finite())
                })
        };
        if cells.insert(cell.clone(), value).is_some() {
            return Err(format!("worksheet {sheet_part} repeats cell {cell}"));
        }
    }
    Ok(ParsedSheet { cells })
}

pub(super) fn patch_workbook_sheets(
    workbook: &EmbeddedWorkbook,
    edits: &[ChartCellEdit],
) -> Result<Vec<u8>, String> {
    if edits.is_empty() {
        return Err("no workbook edits were staged".to_string());
    }
    let mut per_sheet: BTreeMap<String, Vec<(&str, f64)>> = BTreeMap::new();
    for edit in edits {
        if edit.workbook_part != workbook.part {
            return Err(format!(
                "cell edit targets {} instead of {}",
                edit.workbook_part, workbook.part
            ));
        }
        let Some(sheet_part) = workbook.sheets.get(&edit.sheet) else {
            return Err(format!("worksheet '{}' is missing from {}", edit.sheet, workbook.part));
        };
        per_sheet
            .entry(sheet_part.clone())
            .or_default()
            .push((edit.cell.as_str(), edit.desired_value));
    }
    let mut updated_parts: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    for (sheet_part, updates) in &per_sheet {
        let bytes = read_part_bytes(&workbook.bytes, sheet_part)
            .map_err(|error| format!("could not read {sheet_part}: {error}"))?
            .ok_or_else(|| format!("worksheet part {sheet_part} is missing"))?;
        let xml = String::from_utf8(bytes)
            .map_err(|_| format!("worksheet {sheet_part} is not UTF-8"))?;
        let updated = patch_sheet_cells(&xml, updates, sheet_part)?;
        if updated == xml {
            return Err(format!("workbook cell edit made no change in {sheet_part}"));
        }
        updated_parts.insert(sheet_part.clone(), updated.into_bytes());
    }
    let targets: Vec<String> = updated_parts.keys().cloned().collect();
    let updated = crate::ooxml::rewrite_package(&workbook.bytes, &targets, |name, content| {
        let Some(replacement) = updated_parts.get(name) else {
            return Ok(None);
        };
        if replacement.as_slice() == content {
            return Ok(None);
        }
        Ok(Some(replacement.clone()))
    })
    .map_err(|error| format!("rewriting embedded workbook {} failed: {error}", workbook.part))?;
    if updated.as_slice() == workbook.bytes.as_slice() {
        return Err("embedded workbook did not change".to_string());
    }
    verify_workbook_patch(workbook, &updated, edits)?;
    Ok(updated)
}

fn strip_cell_type_attr(open_tag: &str, name: &str) -> String {
    let mut current = open_tag.to_string();
    loop {
        let mut found = None;
        for separator in [" ", "\t", "\n", "\r"] {
            let needle = format!("{separator}{name}=\"");
            if let Some(position) = current.find(&needle) {
                found = Some((position, needle.len()));
                break;
            }
        }
        let Some((position, length)) = found else {
            break;
        };
        let value_start = position + length;
        let Some(quote) = current[value_start..].find('"') else {
            break;
        };
        let end = value_start + quote + 1;
        current.replace_range(position..end, "");
    }
    current
}

fn patch_sheet_cells(
    sheet_xml: &str,
    updates: &[(&str, f64)],
    sheet_part: &str,
) -> Result<String, String> {
    let document = Document::parse(sheet_xml)
        .map_err(|error| format!("worksheet {sheet_part} is not valid XML: {error}"))?;
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for (cell_ref, value) in updates {
        let cell_ref: &str = *cell_ref;
        let value: f64 = *value;
        if !seen.insert(cell_ref) {
            return Err(format!("duplicate workbook edit for {cell_ref}"));
        }
        if !value.is_finite() {
            return Err(format!("workbook value for {cell_ref} is not finite"));
        }
        let matches: Vec<(usize, &crate::ooxml::xml::Element)> = document
            .elements
            .iter()
            .enumerate()
            .filter(|(_, element)| {
                element.local == "c"
                    && attr_any_local(element, "r")
                        .and_then(canonical_cell_reference)
                        .as_deref()
                        == Some(cell_ref)
            })
            .collect();
        let [(cell_index, cell)] = matches.as_slice() else {
            return Err(format!(
                "workbook cell {sheet_part}!{cell_ref} is missing or ambiguous"
            ));
        };
        let descendants = document.descendants(*cell_index);
        // A formula cell is verified through its cached numeric `<v>`; the
        // edit replaces that cache text while the `<f>` formula stays verbatim.
        let existing_value = descendants
            .into_iter()
            .find(|(_, element)| element.local == "v")
            .map(|(_, element)| element);
        let open_tag = sheet_xml
            .get(cell.start..cell.open_end)
            .ok_or_else(|| "cell open tag range is invalid".to_string())?;
        let cleaned = strip_cell_type_attr(open_tag, "t");
        if cleaned.as_str() != open_tag {
            edits.push((cell.start, cell.open_end, cleaned));
        }
        match existing_value {
            Some(v) if !v.self_closing => {
                let close_start = v
                    .close_start
                    .ok_or_else(|| "cell value tag has no closing tag".to_string())?;
                let old = sheet_xml
                    .get(v.open_end..close_start)
                    .ok_or_else(|| "cell value range is invalid".to_string())?
                    .trim();
                if old
                    .parse::<f64>()
                    .ok()
                    .is_some_and(|old| old.is_finite() && (old - value).abs() <= 1e-9)
                {
                    continue;
                }
                edits.push((v.open_end, close_start, format_number(value)));
            }
            Some(v) => {
                edits.push((v.start, v.end, format!("<v>{}</v>", format_number(value))));
            }
            None => {
                if cell.self_closing {
                    return Err(format!(
                        "self-closing workbook cell {sheet_part}!{cell_ref} cannot receive a value"
                    ));
                }
                let close_start = cell
                    .close_start
                    .ok_or_else(|| "cell has no closing tag".to_string())?;
                edits.push((
                    close_start,
                    close_start,
                    format!("<v>{}</v>", format_number(value)),
                ));
            }
        }
    }
    edits.sort_by(|left, right| right.0.cmp(&left.0));
    let mut output = sheet_xml.to_string();
    for (start, end, replacement) in edits {
        if start > end
            || end > output.len()
            || !output.is_char_boundary(start)
            || !output.is_char_boundary(end)
        {
            return Err("worksheet edit range is outside the XML".to_string());
        }
        output.replace_range(start..end, &replacement);
    }
    Ok(output)
}

fn verify_workbook_patch(
    original: &EmbeddedWorkbook,
    updated_bytes: &[u8],
    edits: &[ChartCellEdit],
) -> Result<(), String> {
    let updated = parse_embedded_workbook(original.part.clone(), updated_bytes.to_vec())?;
    let before_names: BTreeSet<String> = part_names(&original.bytes)
        .map_err(|error| format!("could not list embedded workbook parts: {error}"))?
        .into_iter()
        .collect();
    let after_names: BTreeSet<String> = part_names(updated_bytes)
        .map_err(|error| format!("could not list patched workbook parts: {error}"))?
        .into_iter()
        .collect();
    if before_names != after_names {
        return Err("embedded workbook part list changed".to_string());
    }
    let mut edited_parts: BTreeSet<String> = BTreeSet::new();
    for edit in edits {
        if let Some(part) = original.sheets.get(&edit.sheet) {
            edited_parts.insert(part.clone());
        }
    }
    for name in &before_names {
        let before = read_part_bytes(&original.bytes, name)
            .map_err(|error| format!("could not read original workbook part {name}: {error}"))?
            .ok_or_else(|| format!("original workbook part {name} is missing"))?;
        let after = read_part_bytes(updated_bytes, name)
            .map_err(|error| format!("could not read patched workbook part {name}: {error}"))?
            .ok_or_else(|| format!("patched workbook part {name} is missing"))?;
        if !edited_parts.contains(name) && before != after {
            return Err(format!("untouched workbook part {name} changed"));
        }
    }
    for (sheet_name, old_sheet) in &original.parsed {
        let Some(new_sheet) = updated.parsed.get(sheet_name) else {
            return Err(format!("worksheet '{sheet_name}' disappeared"));
        };
        let old_keys: Vec<&String> = old_sheet.cells.keys().collect();
        let new_keys: Vec<&String> = new_sheet.cells.keys().collect();
        if old_keys != new_keys {
            return Err(format!("worksheet '{sheet_name}' cell set changed"));
        }
        for (cell, old_value) in &old_sheet.cells {
            let expected = edits
                .iter()
                .find(|edit| edit.sheet.as_str() == sheet_name.as_str() && edit.cell.as_str() == cell.as_str())
                .map(|edit| edit.desired_value);
            let actual = new_sheet.cells.get(cell).copied().flatten();
            let matches = match (expected, actual) {
                (Some(expected), Some(actual)) => (expected - actual).abs() <= 1e-9,
                (None, None) => true,
                (None, Some(old)) => match *old_value {
                    Some(expected) => (expected - old).abs() <= 1e-9,
                    None => false,
                },
                (Some(_), None) => false,
            };
            if !matches {
                return Err(format!(
                    "patched worksheet '{sheet_name}' cell {cell} does not hold the planned value"
                ));
            }
        }
    }
    Ok(())
}

fn format_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_string()
    } else {
        format!("{value}")
    }
}
