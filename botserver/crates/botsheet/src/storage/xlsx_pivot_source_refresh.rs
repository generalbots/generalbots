//! Safe pivot cache record refresh for worksheet source edits (#4245).
//!
//! When a cell edit intersects a local worksheet-sourced pivot cache, rebuild
//! only the affected `<r>` record cells in `pivotCacheRecordsN.xml`. The cache
//! definition, pivot tables and shared items stay byte-identical. Any cache
//! whose records cannot be matched safely to the source range (wrong row/field
//! shape, missing part, shared item not listed, named table/external source)
//! refuses the save instead of writing a stale cache.

use std::collections::{BTreeMap, HashSet};

use crate::types::Spreadsheet;

use super::xlsx_pivot_refresh::parse_range;
use super::xlsx_pivot_records::{parse_record_rows, render_record_cell, CacheField};
use super::xlsx_xml::{is_spreadsheet_ns, plain_attr, resolve_package_target, XmlScanner};

pub(super) type ChangedCells = HashSet<(String, u32, u32)>;

pub(super) fn refresh_pivot_caches(
    entries: &mut [(String, Vec<u8>)],
    sheet: &Spreadsheet,
    changed: &ChangedCells,
) -> Result<(), String> {
    if changed.is_empty() {
        return Ok(());
    }
    for index in 0..entries.len() {
        let (name, definition) = {
            let (name, data) = &entries[index];
            (name.clone(), String::from_utf8_lossy(data).into_owned())
        };
        let Some(file) = name.strip_prefix("xl/pivotCache/") else {
            continue;
        };
        if file.contains("/_rels/")
            || !(file.starts_with("pivotCacheDefinition") && file.ends_with(".xml"))
        {
            continue;
        }
        if let Some((target, bytes)) =
            refreshed_records_part(&name, &definition, entries, sheet, changed)?
        {
            if let Some(entry) = entries.iter_mut().find(|(part, _)| part == &target) {
                entry.1 = bytes;
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct CacheDefinitionInfo {
    source_type: Option<String>,
    sheet: Option<String>,
    reference: Option<String>,
    table_name: Option<String>,
    fields: Vec<CacheField>,
}

fn parse_cache_definition_info(xml: &str) -> Result<CacheDefinitionInfo, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut info = CacheDefinitionInfo::default();
    let mut current_field: Option<CacheField> = None;
    let mut in_shared = false;
    let mut seen_root = false;
    while let Some(tag) = scanner.next_tag()? {
        if is_spreadsheet_ns(tag.ns.as_deref()) {
            match tag.local.as_str() {
                "pivotCacheDefinition" => seen_root = true,
                "cacheSource" if !tag.closing => {
                    info.source_type = plain_attr(&tag, "type").map(str::to_string)
                }
                "worksheetSource" if !tag.closing => {
                    info.sheet = plain_attr(&tag, "sheet").map(str::to_string);
                    info.reference = plain_attr(&tag, "ref").map(str::to_string);
                    info.table_name = plain_attr(&tag, "name").map(str::to_string);
                }
                "cacheField" if !tag.closing => {
                    if tag.self_closing {
                        info.fields.push(CacheField::default());
                    } else {
                        current_field = Some(CacheField::default());
                    }
                }
                "cacheField" if tag.closing => {
                    if let Some(field) = current_field.take() {
                        info.fields.push(field);
                    }
                }
                "sharedItems" if !tag.closing => {
                    if let Some(field) = current_field.as_mut() {
                        field.shared.get_or_insert_with(Vec::new);
                        in_shared = !tag.self_closing;
                    }
                }
                "sharedItems" if tag.closing => in_shared = false,
                "s" | "n" | "b" | "e" if in_shared && !tag.closing => {
                    if let (Some(field), Some(value)) =
                        (current_field.as_mut(), plain_attr(&tag, "v"))
                    {
                        field
                            .shared
                            .get_or_insert_with(Vec::new)
                            .push((tag.local.clone(), value.to_string()));
                    }
                }
                _ => {}
            }
        }
    }
    if !seen_root {
        return Err("pivot cache definition root is missing".to_string());
    }
    Ok(info)
}

fn refreshed_records_part(
    definition_name: &str,
    definition_xml: &str,
    entries: &[(String, Vec<u8>)],
    sheet: &Spreadsheet,
    changed: &ChangedCells,
) -> Result<Option<(String, Vec<u8>)>, String> {
    let info = parse_cache_definition_info(definition_xml)?;
    if !info
        .source_type
        .as_deref()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("worksheet"))
    {
        return Err(format!(
            "pivot cache source type '{}' cannot be verified offline; refusing a possibly stale dependent cache",
            info.source_type.as_deref().unwrap_or("unknown")
        ));
    }
    if info.sheet.is_none() && info.reference.is_none() && info.table_name.is_none() {
        return Err(
            "pivot cache has no worksheetSource; dependency cannot be verified offline".to_string(),
        );
    }
    let source_sheet = info.sheet.clone();
    let source_reference = info.reference.clone();
    let source_table = info.table_name.clone();
    let mut intersects = false;
    if let Some(sheet_name) = source_sheet.as_deref() {
        if let Some((r0, c0, r1, c1)) = source_reference.as_deref().and_then(parse_range) {
            intersects = changed.iter().any(|(name, row, col)| {
                name.eq_ignore_ascii_case(sheet_name)
                    && *row >= r0
                    && *row <= r1
                    && *col >= c0
                    && *col <= c1
            });
        } else if let Some(table_name) = source_table.as_deref() {
            if let Some(worksheet) = sheet
                .worksheets
                .iter()
                .find(|ws| ws.name.eq_ignore_ascii_case(sheet_name))
            {
                if let Some(table) = worksheet.tables.as_ref().and_then(|tables| {
                    tables
                        .iter()
                        .find(|table| table.name.eq_ignore_ascii_case(table_name))
                }) {
                    intersects = changed.iter().any(|(name, row, col)| {
                        name.eq_ignore_ascii_case(sheet_name)
                            && *row >= table.start_row
                            && *row <= table.end_row
                            && *col >= table.start_col
                            && *col <= table.end_col
                    });
                }
            }
        } else {
            intersects = changed
                .iter()
                .any(|(name, _, _)| name.eq_ignore_ascii_case(sheet_name));
        }
    } else if let Some(table_name) = source_table.as_deref() {
        for worksheet in &sheet.worksheets {
            let Some(table) = worksheet.tables.as_ref().and_then(|tables| {
                tables
                    .iter()
                    .find(|table| table.name.eq_ignore_ascii_case(table_name))
            }) else {
                continue;
            };
            intersects |= changed.iter().any(|(name, row, col)| {
                name.eq_ignore_ascii_case(&worksheet.name)
                    && *row >= table.start_row
                    && *row <= table.end_row
                    && *col >= table.start_col
                    && *col <= table.end_col
            });
        }
    }
    if !intersects {
        return Ok(None);
    }
    let source_label = match (
        source_sheet.as_deref(),
        source_reference.as_deref(),
        source_table.as_deref(),
    ) {
        (Some(sheet), Some(reference), _) => format!("{sheet}!{reference}"),
        (Some(sheet), None, Some(table)) => format!("{sheet}!{table}"),
        (_, _, Some(table)) => table.to_string(),
        (Some(sheet), None, None) => sheet.to_string(),
        _ => "unknown source".to_string(),
    };
    let refuse = |reason: &str| {
        format!(
            "changed cells intersect pivot cache source {source_label}; {reason}; refusing to preserve a stale cache offline"
        )
    };
    let Some(sheet_name) = source_sheet.as_deref() else {
        return Err(refuse("worksheet source has no sheet name"));
    };
    let Some(reference) = source_reference.as_deref() else {
        return Err(refuse(
            "named table pivot sources cannot be refreshed offline",
        ));
    };
    let Some((r0, c0, r1, c1)) = parse_range(reference) else {
        return Err(refuse("cache source range is not a rectangular A1 range"));
    };
    let Some(worksheet) = sheet
        .worksheets
        .iter()
        .find(|ws| ws.name.eq_ignore_ascii_case(sheet_name))
    else {
        return Err(refuse("source worksheet is missing from the model"));
    };
    if worksheet.data.is_empty() {
        return Err(refuse("source worksheet cells are unavailable in the model"));
    }
    let width = (c1.saturating_sub(c0) + 1) as usize;
    let expected_rows = r1.saturating_sub(r0) as usize;
    if expected_rows == 0 || info.fields.len() != width {
        return Err(refuse(
            "pivot cache field count does not match the source range",
        ));
    }
    let Some(file) = definition_name.rsplit('/').next() else {
        return Err(refuse("pivot cache definition path is invalid"));
    };
    let rels_path = format!("xl/pivotCache/_rels/{file}.rels");
    let Some(rels_data) = entries
        .iter()
        .find(|(name, _)| name == &rels_path)
        .map(|(_, data)| data)
    else {
        return Err(refuse("pivot cache records relationship is missing"));
    };
    let rels_xml = String::from_utf8_lossy(rels_data);
    let mut scanner = XmlScanner::new(rels_xml.as_ref());
    let mut records_target = None;
    while let Some(tag) = scanner.next_tag()? {
        if tag.local != "Relationship" || tag.closing {
            continue;
        }
        let kind = plain_attr(&tag, "Type").unwrap_or("");
        let target = plain_attr(&tag, "Target").unwrap_or("");
        if kind.ends_with("/pivotCacheRecords") {
            records_target = resolve_package_target("xl/pivotCache", target);
            break;
        }
    }
    let Some(records_target) = records_target else {
        return Err(refuse("pivot cache records part is not linked"));
    };
    let Some(records_data) = entries
        .iter()
        .find(|(name, _)| name == &records_target)
        .map(|(_, data)| data)
    else {
        return Err(refuse("pivot cache records part is missing"));
    };
    let records_xml = String::from_utf8_lossy(records_data).into_owned();
    let rows = match parse_record_rows(&records_xml, width, expected_rows) {
        Ok(rows) => rows,
        Err(reason) => return Err(refuse(&reason)),
    };
    let mut desired: BTreeMap<(usize, usize), String> = BTreeMap::new();
    for (sheet_label, row, col) in changed {
        if !sheet_label.eq_ignore_ascii_case(sheet_name)
            || *row < r0
            || *row > r1
            || *col < c0
            || *col > c1
        {
            continue;
        }
        if *row == r0 {
            return Err(refuse(
                "changed cell is in the header row of the pivot source",
            ));
        }
        let record_index = (*row - (r0 + 1)) as usize;
        let column_index = (*col - c0) as usize;
        let raw_value = worksheet
            .data
            .get(&format!("{row},{col}"))
            .and_then(|cell| cell.value.as_deref())
            .unwrap_or("");
        let existing = &rows[record_index].cells[column_index];
        let rendered = render_record_cell(
            &info.fields[column_index],
            existing,
            raw_value,
            &records_xml,
            &refuse,
        )?;
        desired.insert((record_index, column_index), rendered);
    }
    if desired.is_empty() {
        return Ok(None);
    }
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for ((record_index, column_index), replacement) in desired {
        let cell = &rows[record_index].cells[column_index];
        if records_xml.get(cell.start..cell.end) == Some(replacement.as_str()) {
            continue;
        }
        edits.push((cell.start, cell.end, replacement));
    }
    if edits.is_empty() {
        return Ok(None);
    }
    edits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    let mut out = records_xml;
    for (start, end, replacement) in edits {
        if start > end || end > out.len() {
            return Err(refuse("pivot cache record edit range is invalid"));
        }
        out.replace_range(start..end, &replacement);
    }
    Ok(Some((records_target, out.into_bytes())))
}
