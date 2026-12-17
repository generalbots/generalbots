//! Workbook-context resolution for validation lists and formula conditional
//! formats (#4262). Runs after the umya import so the raw package can supply
//! defined names, scoped-name collisions, structured tables and formula text
//! without flattening dynamic sources or touching query metadata.

use std::collections::HashMap;

use crate::types::Worksheet;

use super::xlsx_rules::literal_list_values;
use super::xlsx_rules_eval::resolve_list_source;
use super::xlsx_rules_tables::{
    parse_defined_names, parse_tables, read_entries, relationship_map, DefinedName,
};
use super::xlsx_xml::{
    is_spreadsheet_tag, plain_attr, resolve_package_target, relationship_attr, xml_unescape,
    XmlScanner,
};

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
    for table in &tables {
        let Some(worksheet) = worksheets.get_mut(table.sheet_index) else {
            continue;
        };
        let Some(config) = worksheet
            .tables
            .as_mut()
            .and_then(|tables| {
                tables
                    .iter_mut()
                    .find(|config| config.name.eq_ignore_ascii_case(&table.name))
            })
        else {
            continue;
        };
        if !table.columns.is_empty() {
            config.columns = Some(table.columns.clone());
        }
    }
    let mut updates: Vec<(
        usize,
        String,
        Option<Vec<String>>,
        Option<&'static str>,
        Option<String>,
    )> = Vec::new();
    for (ws_index, worksheet) in worksheets.iter().enumerate() {
        let Some(validations) = worksheet.validations.as_ref() else {
            continue;
        };
        for (key, rule) in validations {
            if rule.validation_type != "list" {
                continue;
            }
            let (row, col) = parse_cell_key(key).unwrap_or((0, 0));
            let (resolved, source, expression) = match rule.value1.as_deref() {
                Some(raw) => {
                    let resolved = resolve_list_source(
                        raw,
                        ws_index,
                        row,
                        col,
                        &defined,
                        &tables,
                        worksheets,
                    );
                    let source = if resolved.is_some() {
                        classify_list_source(raw, ws_index, &defined)
                    } else {
                        "unresolved"
                    };
                    let expression = if resolved.is_some() {
                        browser_list_expression(raw, ws_index, &defined)
                    } else {
                        None
                    };
                    (resolved, Some(source), expression)
                }
                None => (None, Some("unresolved"), None),
            };
            updates.push((ws_index, key.clone(), resolved, source, expression));
        }
    }
    for (ws_index, key, allowed, source, expression) in updates {
        if let Some(worksheet) = worksheets.get_mut(ws_index) {
            if let Some(rule) = worksheet
                .validations
                .as_mut()
                .and_then(|map| map.get_mut(&key))
            {
                rule.allowed_values = allowed;
                rule.list_source = source.map(String::from);
                rule.list_expression = expression;
            }
        }
    }
    resolve_conditional_conditions(&files, &workbook_text, worksheets);
}

fn parse_cell_key(key: &str) -> Option<(u32, u32)> {
    let (row, col) = key.split_once(',')?;
    Some((row.trim().parse().ok()?, col.trim().parse().ok()?))
}

/// Expression the browser evaluates live for a resolved list: follow a
/// workbook/sheet name to its target formula, otherwise keep the direct source
/// formula. Literals and unresolved rules stay `None` (the browser falls back
/// to `value1`/`allowed_values`).
fn browser_list_expression(
    raw: &str,
    ws_index: usize,
    defined: &[DefinedName],
) -> Option<String> {
    let trimmed = raw.trim();
    let mut current = trimmed.strip_prefix('=').unwrap_or(trimmed).trim().to_string();
    if current.is_empty() || literal_list_values(&current).is_some() {
        return None;
    }
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..8 {
        let target = defined
            .iter()
            .find(|item| {
                item.local_sheet == Some(ws_index) && item.name.eq_ignore_ascii_case(&current)
            })
            .or_else(|| {
                defined.iter().find(|item| {
                    item.local_sheet.is_none() && item.name.eq_ignore_ascii_case(&current)
                })
            });
        let Some(target) = target else {
            return Some(current);
        };
        let key = match target.local_sheet {
            Some(sheet) => format!("sheet:{sheet}:{}", target.name.to_ascii_lowercase()),
            None => format!("workbook:{}", target.name.to_ascii_lowercase()),
        };
        if seen.contains(&key) {
            return None;
        }
        seen.push(key);
        let value = target.value.trim();
        let next = value.strip_prefix('=').unwrap_or(value).trim();
        if next.is_empty() {
            return None;
        }
        if literal_list_values(next).is_some() {
            return Some(next.to_string());
        }
        current = next.to_string();
    }
    None
}

fn classify_list_source(
    raw: &str,
    ws_index: usize,
    defined: &[DefinedName],
) -> &'static str {
    let trimmed = raw.trim();
    let formula = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
    if literal_list_values(formula).is_some() {
        return "literal";
    }
    if formula.contains('(') {
        return "expression";
    }
    if formula.contains('[') {
        return "structured";
    }
    if formula.contains('!') || formula.contains(':') {
        return "range";
    }
    if defined
        .iter()
        .any(|name| name.local_sheet == Some(ws_index) && name.name.eq_ignore_ascii_case(formula))
    {
        return "scoped_name";
    }
    if defined
        .iter()
        .any(|name| name.local_sheet.is_none() && name.name.eq_ignore_ascii_case(formula))
    {
        return "named_range";
    }
    let chars: Vec<char> = formula.chars().collect();
    if chars.first().is_some_and(|ch| ch.is_ascii_alphabetic())
        && chars.iter().any(|ch| ch.is_ascii_digit())
    {
        return "range";
    }
    "unresolved"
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
        if let Some((_, target)) = rels.get(rid) {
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
    let mut current: Option<(u32, String, String)> = None;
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
                if let Some((priority, rule_type, operator)) = current.take() {
                    if let Some(condition) =
                        condition_from_rule(&rule_type, &operator, formula.take())
                    {
                        map.insert(priority, condition);
                    }
                }
            }
            continue;
        }
        if tag.local == "cfRule" {
            let priority = plain_attr(&tag, "priority")
                .and_then(|value| value.parse::<u32>().ok())
                .unwrap_or(0)
                .max(1);
            let rule_type = plain_attr(&tag, "type").unwrap_or_default().to_string();
            let operator = plain_attr(&tag, "operator").unwrap_or_default().to_string();
            current = Some((priority, rule_type, operator));
            formula = None;
            if tag.self_closing {
                if let Some((priority, rule_type, operator)) = current.take() {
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
