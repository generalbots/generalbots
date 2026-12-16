//! Workbook-context resolution for validation lists and formula conditional
//! formats (#4262). Runs after the umya import so the raw package can supply
//! defined names, scoped-name collisions, structured tables and formula text
//! without flattening dynamic sources or touching query metadata.

use std::collections::{HashMap, HashSet};
use std::io::Read;

use crate::types::{CellData, Worksheet};

use super::xlsx_cell_scan::parse_reference;
use super::xlsx_layout::{split_defined_union, strip_defined_name_sheet};
use super::xlsx_rules::literal_list_values;
use super::xlsx_xml::{
    is_spreadsheet_tag, plain_attr, resolve_package_target, relationship_attr, xml_unescape,
    XmlScanner,
};

#[derive(Clone)]
struct DefinedName {
    name: String,
    local_sheet: Option<usize>,
    value: String,
}

struct TableInfo {
    name: String,
    sheet_index: usize,
    start_row: u32,
    start_col: u32,
    end_row: u32,
    end_col: u32,
    columns: Vec<String>,
}

pub(crate) fn resolve_workbook_rules(bytes: &[u8], worksheets: &mut [Worksheet]) {
    let Ok(files) = read_entries(bytes) else {
        return;
    };
    let Some(workbook_xml) = files.get("xl/workbook.xml") else {
        return;
    };
    let workbook_text = String::from_utf8_lossy(workbook_xml);
    let defined = parse_defined_names(&workbook_text);
    let tables = parse_tables(&files, &workbook_text, worksheets);
    let mut updates: Vec<(usize, String, Option<Vec<String>>)> = Vec::new();
    for (ws_index, worksheet) in worksheets.iter().enumerate() {
        let Some(validations) = worksheet.validations.as_ref() else {
            continue;
        };
        for (key, rule) in validations {
            if rule.validation_type != "list" {
                continue;
            }
            let resolved = match rule.value1.as_deref() {
                Some(raw) => {
                    if let Some(values) = literal_list_values(raw) {
                        Some(values)
                    } else {
                        let mut visited = HashSet::new();
                        resolve_source(
                            raw,
                            ws_index,
                            &defined,
                            &tables,
                            worksheets,
                            &mut visited,
                            0,
                        )
                    }
                }
                None => None,
            };
            updates.push((ws_index, key.clone(), resolved));
        }
    }
    for (ws_index, key, allowed) in updates {
        if let Some(worksheet) = worksheets.get_mut(ws_index) {
            if let Some(rule) = worksheet
                .validations
                .as_mut()
                .and_then(|map| map.get_mut(&key))
            {
                rule.allowed_values = allowed;
            }
        }
    }
    resolve_conditional_conditions(&files, &workbook_text, worksheets);
}

fn read_entries(bytes: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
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

fn parse_defined_names(workbook_xml: &str) -> Vec<DefinedName> {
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

fn parse_tables(
    files: &HashMap<String, Vec<u8>>,
    workbook_xml: &str,
    worksheets: &[Worksheet],
) -> Vec<TableInfo> {
    let rels = files
        .get("xl/_rels/workbook.xml.rels")
        .map(|data| String::from_utf8_lossy(data))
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
        if let Some(target) = rels.get(rid) {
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
        let Some(rels_data) = files.get(&rels_path) else {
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
            let Some(data) = files.get(&part) else {
                continue;
            };
            if let Some(table) = parse_table(&String::from_utf8_lossy(data), sheet_index) {
                tables.push(table);
            }
        }
    }
    tables
}

fn relationship_map(rels_xml: &str) -> HashMap<String, (String, String)> {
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
            name = plain_attr(&tag, "name").map(str::to_string);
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

fn resolve_source(
    raw: &str,
    ws_index: usize,
    defined: &[DefinedName],
    tables: &[TableInfo],
    worksheets: &[Worksheet],
    visited: &mut HashSet<String>,
    depth: usize,
) -> Option<Vec<String>> {
    if depth > 8 {
        return None;
    }
    let expr = raw.trim();
    let expr = expr.strip_prefix('=').unwrap_or(expr).trim();
    if expr.is_empty() {
        return None;
    }
    if let Some(values) = literal_list_values(expr) {
        return Some(values);
    }
    if expr.contains('(') || expr.contains(')') {
        return None;
    }
    if let Some(values) = resolve_structured(expr, tables, worksheets) {
        return Some(values);
    }
    if expr.contains('!') || expr.starts_with('\'') || looks_like_range(expr) {
        return resolve_range(expr, ws_index, worksheets);
    }
    if expr.chars().any(|ch| matches!(ch, '&' | '+' | '*' | '/' | '^' | '%' | '<' | '>' | '=' | '"')) {
        return None;
    }
    let local = defined.iter().find(|name| {
        name.local_sheet == Some(ws_index) && name.name.eq_ignore_ascii_case(expr)
    });
    let workbook = defined
        .iter()
        .find(|name| name.local_sheet.is_none() && name.name.eq_ignore_ascii_case(expr));
    let Some(target) = local.or(workbook) else {
        return None;
    };
    if !visited.insert(target.name.to_ascii_lowercase()) {
        return None;
    }
    let result = resolve_source(
        &target.value,
        ws_index,
        defined,
        tables,
        worksheets,
        visited,
        depth + 1,
    );
    visited.remove(&target.name.to_ascii_lowercase());
    result
}

fn looks_like_range(expr: &str) -> bool {
    let cleaned = expr.replace('$', "");
    let mut pieces = cleaned.split(':');
    let Some(first) = pieces.next() else {
        return false;
    };
    if parse_reference(first.trim()).is_none() {
        return false;
    }
    match pieces.next() {
        Some(second) => parse_reference(second.trim()).is_some() && pieces.next().is_none(),
        None => true,
    }
}

fn resolve_structured(
    expr: &str,
    tables: &[TableInfo],
    worksheets: &[Worksheet],
) -> Option<Vec<String>> {
    let open = expr.find('[')?;
    let close = expr.rfind(']')?;
    if close <= open + 1 || close + 1 != expr.len() {
        return None;
    }
    let table_name = expr[..open].trim();
    let column = expr[open + 1..close].trim().trim_start_matches('[').trim_end_matches(']').trim();
    if table_name.is_empty() || column.is_empty() {
        return None;
    }
    let table = tables
        .iter()
        .find(|table| table.name.eq_ignore_ascii_case(table_name))?;
    let column_index = table
        .columns
        .iter()
        .position(|name| name.eq_ignore_ascii_case(column))?;
    let worksheet = worksheets.get(table.sheet_index)?;
    let mut values = Vec::new();
    for row in table.start_row..=table.end_row {
        let col = table.start_col + column_index as u32;
        if let Some(value) = cell_text(worksheet.data.get(&format!("{row},{col}"))) {
            values.push(value);
        }
    }
    Some(values)
}

fn resolve_range(
    expr: &str,
    ws_index: usize,
    worksheets: &[Worksheet],
) -> Option<Vec<String>> {
    let mut values = Vec::new();
    for part in split_defined_union(expr) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let sheet_name = sheet_name_before_bang(part);
        let target_index = match sheet_name {
            Some(name) => worksheets
                .iter()
                .position(|worksheet| worksheet.name.eq_ignore_ascii_case(&name))?,
            None => ws_index,
        };
        let range = strip_defined_name_sheet(part).trim().replace('$', "");
        let mut pieces = range.split(':');
        let first = parse_reference(pieces.next()?.trim())?;
        let second = match pieces.next() {
            Some(text) => parse_reference(text.trim())?,
            None => first,
        };
        if pieces.next().is_some() {
            return None;
        }
        let worksheet = worksheets.get(target_index)?;
        for row in first.0.min(second.0)..=first.0.max(second.0) {
            for col in first.1.min(second.1)..=first.1.max(second.1) {
                if let Some(value) = cell_text(worksheet.data.get(&format!("{row},{col}"))) {
                    values.push(value);
                }
            }
        }
    }
    Some(values)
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
            if raw.starts_with('\'') && raw.ends_with('\'') && raw.len() >= 2 {
                return Some(raw[1..raw.len() - 1].replace("''", "'"));
            }
            return Some(raw.to_string());
        }
        index += 1;
    }
    None
}

fn cell_text(cell: Option<&CellData>) -> Option<String> {
    let cell = cell?;
    let owned;
    let value = if let Some(value) = cell.value.as_deref() {
        value
    } else if let Some(typed) = cell.typed.as_ref() {
        owned = typed.to_string();
        owned.as_str()
    } else {
        return None;
    };
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn resolve_conditional_conditions(
    files: &HashMap<String, Vec<u8>>,
    workbook_xml: &str,
    worksheets: &mut [Worksheet],
) {
    let rels = files
        .get("xl/_rels/workbook.xml.rels")
        .map(|data| relationship_map(&String::from_utf8_lossy(data)))
        .unwrap_or_default();
    let mut sheet_parts: HashMap<String, String> = HashMap::new();
    let mut scanner = XmlScanner::new(workbook_xml);
    while let Ok(Some(tag)) = scanner.next_tag() {
        if !is_spreadsheet_tag(&tag, "sheet") {
            continue;
        }
        let name = plain_attr(&tag, "name").unwrap_or_default().to_string();
        let rid = relationship_attr(&tag, "id").unwrap_or_default();
        if let Some((_, target)) = rels.get(&rid) {
            if let Some(part) = resolve_package_target("xl", target) {
                sheet_parts.insert(name, part);
            }
        }
    }
    for worksheet in worksheets.iter_mut() {
        let Some(part) = sheet_parts.get(&worksheet.name) else {
            continue;
        };
        let Some(xml) = files.get(part) else {
            continue;
        };
        let conditions = parse_cf_conditions(&String::from_utf8_lossy(xml));
        if let Some(rules) = worksheet.conditional_formats.as_mut() {
            for rule in rules {
                if let Some(condition) = conditions.get(&rule.priority) {
                    rule.condition = condition.clone();
                }
            }
        }
    }
}

fn parse_cf_conditions(xml: &str) -> HashMap<u32, String> {
    let mut scanner = XmlScanner::new(xml);
    let mut map = HashMap::new();
    let mut current: Option<(u32, String, String, String)> = None;
    let mut formula: Option<String> = None;
    let mut formula_open: Option<usize> = None;
    while let Ok(Some(tag)) = scanner.next_tag() {
        if tag.closing {
            if tag.local == "formula" {
                if let Some(start) = formula_open.take() {
                    if start <= tag.start {
                        formula = Some(xml_unescape(&xml[start..tag.start]));
                    }
                }
            } else if tag.local == "cfRule" {
                if let Some((priority, rule_type, operator, _)) = current.take() {
                    if let Some(condition) = condition_from_rule(&rule_type, &operator, formula.take()) {
                        map.insert(priority, condition);
                    }
                }
            }
            continue;
        }
        if tag.local == "cfRule" {
            let priority = plain_attr(&tag, "priority")
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(0);
            let rule_type = plain_attr(&tag, "type").unwrap_or_default().to_string();
            let operator = plain_attr(&tag, "operator").unwrap_or_default().to_string();
            current = Some((priority, rule_type, operator, String::new()));
            formula = None;
            if tag.self_closing {
                if let Some((priority, rule_type, operator, _)) = current.take() {
                    if let Some(condition) = condition_from_rule(&rule_type, &operator, None) {
                        map.insert(priority, condition);
                    }
                }
            }
        } else if tag.local == "formula" {
            if tag.self_closing {
                formula = Some(String::new());
            } else {
                formula_open = Some(tag.end);
            }
        }
    }
    map
}

fn condition_from_rule(rule_type: &str, operator: &str, formula: Option<String>) -> Option<String> {
    let formula = formula.map(|text| text.trim().to_string()).filter(|text| !text.is_empty());
    if rule_type == "expression" {
        return formula;
    }
    if rule_type != "cellIs" {
        return None;
    }
    let symbol = match operator {
        "equal" => "=",
        "notEqual" => "<>",
        "greaterThan" => ">",
        "greaterThanOrEqual" => ">=",
        "lessThan" => "<",
        "lessThanOrEqual" => "<=",
        _ => return None,
    };
    let value = formula?;
    let rhs = if value.starts_with('"') && value.ends_with('"') && value.len() >= 2 {
        value[1..value.len() - 1].replace("\"\"", "\"")
    } else {
        value
    };
    Some(format!("{symbol}{rhs}"))
}
