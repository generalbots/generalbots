//! Raw-package metadata readers for #4262: workbook defined names, table
//! definitions/columns and zip access. Kept separate from the rule resolver.

use std::collections::HashMap;
use std::io::Read;

use crate::types::Worksheet;

use super::xlsx_cell_scan::parse_reference;
use super::xlsx_xml::{
    is_spreadsheet_tag, plain_attr, resolve_package_target, relationship_attr, xml_unescape,
    XmlScanner,
};

#[derive(Clone)]
pub(crate) struct DefinedName {
    pub name: String,
    pub local_sheet: Option<usize>,
    pub value: String,
}

pub(crate) struct TableInfo {
    pub name: String,
    pub sheet_index: usize,
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
    pub columns: Vec<String>,
}

pub(crate) fn read_entries(bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|error| error.to_string())?;
    let mut files = HashMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| error.to_string())?;
        let name = entry.name().map(|name| name.to_string()).unwrap_or_default();
        let mut data = Vec::new();
        entry.read_to_end(&mut data).map_err(|error| error.to_string())?;
        files.insert(name, data);
    }
    Ok(files)
}

pub(crate) fn parse_defined_names(workbook_xml: &str) -> Vec<DefinedName> {
    let mut scanner = XmlScanner::new(workbook_xml);
    let mut names = Vec::new();
    let mut open: Option<(usize, DefinedName)> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if is_spreadsheet_tag(&tag, "definedName") {
            if tag.self_closing {
                continue;
            }
            let name = plain_attr(&tag, "name").unwrap_or_default().to_string();
            let local_sheet = plain_attr(&tag, "localSheetId")
                .and_then(|value| value.trim().parse::<usize>().ok());
            open = Some((
                tag.end,
                DefinedName {
                    name,
                    local_sheet,
                    value: String::new(),
                },
            ));
        } else if tag.closing && tag.local == "definedName" {
            if let Some((start, mut name)) = open.take() {
                if start <= tag.start {
                    name.value = xml_unescape(&workbook_xml[start..tag.start]);
                    names.push(name);
                }
            }
        }
    }
    names
}

pub(crate) fn parse_tables(
    files: &HashMap<String, Vec<u8>>,
    workbook_xml: &str,
    worksheets: &[Worksheet],
) -> Vec<TableInfo> {
    parse_tables_with(
        |name| files.get(name).map(Vec::as_slice),
        workbook_xml,
        worksheets,
    )
}

/// Same as [`parse_tables`] over the preserve path's entry list, avoiding a
/// clone of every package part just to look up table definitions (#4691).
pub(crate) fn parse_tables_from_entries(
    entries: &[(String, Vec<u8>)],
    workbook_xml: &str,
    worksheets: &[Worksheet],
) -> Vec<TableInfo> {
    parse_tables_with(
        |name| {
            entries
                .iter()
                .find(|(part, _)| part == name)
                .map(|(_, data)| data.as_slice())
        },
        workbook_xml,
        worksheets,
    )
}

fn parse_tables_with<'a, F>(
    lookup: F,
    workbook_xml: &str,
    worksheets: &[Worksheet],
) -> Vec<TableInfo>
where
    F: Fn(&str) -> Option<&'a [u8]>,
{
    let rels = lookup("xl/_rels/workbook.xml.rels")
        .map(String::from_utf8_lossy)
        .map(|text| relationship_map(&text))
        .unwrap_or_default();
    let mut sheet_parts: HashMap<String, String> = HashMap::new();
    let mut scanner = XmlScanner::new(workbook_xml);
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !is_spreadsheet_tag(&tag, "sheet") {
            continue;
        }
        let name = plain_attr(&tag, "name").unwrap_or_default().to_string();
        let rid = relationship_attr(&tag, "id").unwrap_or_default();
        if let Some((_, target)) = rels.get(rid) {
            if let Some(part) = resolve_package_target("xl", target) {
                sheet_parts.insert(name, part);
            }
        }
    }
    let mut tables = Vec::new();
    for (sheet_name, sheet_part) in sheet_parts {
        let Some(sheet_index) = worksheets
            .iter()
            .position(|worksheet| worksheet.name == sheet_name)
        else {
            continue;
        };
        let file = sheet_part.rsplit('/').next().unwrap_or(&sheet_part);
        let rels_path = format!("xl/worksheets/_rels/{file}.rels");
        let Some(rels_data) = lookup(&rels_path) else {
            continue;
        };
        let sheet_rels = relationship_map(&String::from_utf8_lossy(rels_data));
        for (kind, target) in sheet_rels.values() {
            if !kind.ends_with("/table") {
                continue;
            }
            let Some(part) = resolve_package_target("xl/worksheets", target) else {
                continue;
            };
            let Some(data) = lookup(&part) else {
                continue;
            };
            if let Some(table) = parse_table(&String::from_utf8_lossy(data), sheet_index) {
                tables.push(table);
            }
        }
    }
    tables
}

pub(crate) fn relationship_map(rels_xml: &str) -> HashMap<String, (String, String)> {
    let mut map = HashMap::new();
    let mut scanner = XmlScanner::new(rels_xml);
    while let Ok(Some(tag)) = scanner.next_tag() {
        if tag.closing || tag.local != "Relationship" {
            continue;
        }
        let id = plain_attr(&tag, "Id").unwrap_or_default().to_string();
        let kind = plain_attr(&tag, "Type").unwrap_or_default().to_string();
        let target = plain_attr(&tag, "Target").unwrap_or_default().to_string();
        if !id.is_empty() && !target.is_empty() {
            map.insert(id, (kind, target));
        }
    }
    map
}

fn parse_table(xml: &str, sheet_index: usize) -> Option<TableInfo> {
    let mut scanner = XmlScanner::new(xml);
    let mut name = None;
    let mut reference = None;
    let mut header_rows = 1u32;
    let mut totals_rows = 0u32;
    let mut columns = Vec::new();
    while let Ok(Some(tag)) = scanner.next_tag() {
        if tag.closing {
            continue;
        }
        if tag.local == "table" {
            name = plain_attr(&tag, "name")
                .or_else(|| plain_attr(&tag, "displayName"))
                .map(str::to_string);
            reference = plain_attr(&tag, "ref").map(str::to_string);
            header_rows = plain_attr(&tag, "headerRowCount")
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(1);
            totals_rows = plain_attr(&tag, "totalsRowCount")
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(0);
        } else if tag.local == "tableColumn" {
            if let Some(column) = plain_attr(&tag, "name") {
                columns.push(column.to_string());
            }
        }
    }
    let name = name?;
    let reference = reference?;
    let mut pieces = reference.split(':');
    let first = parse_reference(pieces.next()?.trim())?;
    let second = match pieces.next() {
        Some(text) => parse_reference(text.trim())?,
        None => first,
    };
    let start_row = first.0.min(second.0);
    let end_row = first.0.max(second.0);
    let data_start = start_row.saturating_add(header_rows);
    let data_end = end_row.saturating_sub(totals_rows);
    Some(TableInfo {
        name,
        sheet_index,
        start_row: data_start,
        start_col: first.1.min(second.1),
        end_row: data_end.max(data_start),
        end_col: first.1.max(second.1),
        columns,
    })
}
