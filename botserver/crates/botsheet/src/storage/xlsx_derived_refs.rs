//! Offline resolution of formula references for the xlsx preserve guard (#4691).
//!
//! Defined names, structured table references and dynamic spill/array ranges
//! can carry derived data that the cell-reference graph does not see. A simple
//! rectangular definition/table range becomes an explicit dependency edge;
//! everything else is reported as untraceable so preservation refuses instead
//! of keeping a stale cache. No network fetch or recalculation is attempted.

use std::collections::{HashMap, HashSet};

use botsheet_core::formulas::parse_cell_ref;
use botsheet_core::types::{NamedRange, Worksheet};

use super::xlsx_derived_classify::NameRef;
use super::xlsx_rules_tables::{parse_defined_names, parse_tables_from_entries, DefinedName};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RangeBox {
    pub(crate) sheet_key: String,
    pub(crate) min_row: u32,
    pub(crate) max_row: u32,
    pub(crate) min_col: u32,
    pub(crate) max_col: u32,
}

impl RangeBox {
    pub(crate) fn contains(&self, sheet_key: &str, row: u32, col: u32) -> bool {
        self.sheet_key == sheet_key
            && row >= self.min_row
            && row <= self.max_row
            && col >= self.min_col
            && col <= self.max_col
    }

    pub(crate) fn label(&self) -> String {
        let start = format!(
            "{}{}",
            super::xlsx_write::get_col_letter(self.min_col + 1),
            self.min_row + 1
        );
        let end = format!(
            "{}{}",
            super::xlsx_write::get_col_letter(self.max_col + 1),
            self.max_row + 1
        );
        if start == end {
            start
        } else {
            format!("{start}:{end}")
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NameResolution {
    Range(RangeBox),
    Constant,
    Untraceable,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TableResolution {
    Range(RangeBox),
    Untraceable,
}

struct TableRange {
    name: String,
    range: RangeBox,
}

/// Workbook-derived reference metadata for one preserve operation.
pub(crate) struct DerivedContext {
    defined: Vec<DefinedName>,
    model_names: Vec<NamedRange>,
    tables: Vec<TableRange>,
    sheet_keys: Vec<String>,
    sheet_indices: HashMap<String, usize>,
}

pub(crate) fn sheet_key(worksheet: &Worksheet, index: usize) -> String {
    if worksheet.name.is_empty() {
        format!("#{index}")
    } else {
        worksheet.name.to_ascii_lowercase()
    }
}

impl DerivedContext {
    pub(crate) fn new(
        worksheets: &[Worksheet],
        named_ranges: &[NamedRange],
        workbook_xml: Option<&str>,
        entries: &[(String, Vec<u8>)],
    ) -> Self {
        let sheet_keys: Vec<String> = worksheets
            .iter()
            .enumerate()
            .map(|(index, worksheet)| sheet_key(worksheet, index))
            .collect();
        let mut sheet_indices = HashMap::new();
        for (index, worksheet) in worksheets.iter().enumerate() {
            if !worksheet.name.is_empty() {
                sheet_indices
                    .entry(worksheet.name.to_ascii_lowercase())
                    .or_insert(index);
            }
            sheet_indices.entry(sheet_keys[index].clone()).or_insert(index);
        }
        let defined = workbook_xml.map(parse_defined_names).unwrap_or_default();
        let mut tables = Vec::new();
        let mut table_names = HashSet::new();
        for (index, worksheet) in worksheets.iter().enumerate() {
            for table in worksheet.tables.iter().flatten() {
                let mut names = vec![table.name.clone()];
                if !table.id.is_empty() && !table.id.eq_ignore_ascii_case(&table.name) {
                    names.push(table.id.clone());
                }
                for name in names {
                    let key = name.trim().to_ascii_lowercase();
                    if key.is_empty() || !table_names.insert(key.clone()) {
                        continue;
                    }
                    tables.push(TableRange {
                        name: key,
                        range: RangeBox {
                            sheet_key: sheet_keys[index].clone(),
                            min_row: table.start_row.min(table.end_row),
                            max_row: table.start_row.max(table.end_row),
                            min_col: table.start_col.min(table.end_col),
                            max_col: table.start_col.max(table.end_col),
                        },
                    });
                }
            }
        }
        if let Some(workbook_xml) = workbook_xml {
            for table in parse_tables_from_entries(entries, workbook_xml, worksheets) {
                let key = table.name.trim().to_ascii_lowercase();
                let Some(owner) = sheet_keys.get(table.sheet_index) else {
                    continue;
                };
                if key.is_empty() || !table_names.insert(key.clone()) {
                    continue;
                }
                let header_row = table.start_row.saturating_sub(1);
                tables.push(TableRange {
                    name: key,
                    range: RangeBox {
                        sheet_key: owner.clone(),
                        min_row: header_row.min(table.end_row),
                        max_row: header_row.max(table.end_row),
                        min_col: table.start_col.min(table.end_col),
                        max_col: table.start_col.max(table.end_col),
                    },
                });
            }
        }
        Self {
            defined,
            model_names: named_ranges.to_vec(),
            tables,
            sheet_keys,
            sheet_indices,
        }
    }

    pub(crate) fn sheet_index(&self, key: &str) -> Option<usize> {
        self.sheet_indices.get(&key.to_ascii_lowercase()).copied()
    }

    pub(crate) fn resolve_name(
        &self,
        name_ref: &NameRef,
        owner_index: usize,
        owner_key: &str,
    ) -> NameResolution {
        let qualified_index = match &name_ref.sheet {
            Some(sheet) => match self.sheet_indices.get(&sheet.to_ascii_lowercase()) {
                Some(index) => Some(*index),
                None => return NameResolution::Untraceable,
            },
            None => None,
        };
        let visible_sheet = qualified_index.unwrap_or(owner_index);
        let raw_matches: Vec<&DefinedName> = self
            .defined
            .iter()
            .filter(|item| item.name.eq_ignore_ascii_case(&name_ref.name))
            .collect();
        if !raw_matches.is_empty() {
            let local: Vec<&DefinedName> = raw_matches
                .iter()
                .filter(|item| item.local_sheet == Some(visible_sheet))
                .copied()
                .collect();
            let chosen: Vec<&DefinedName> = if !local.is_empty() {
                local
            } else {
                raw_matches
                    .iter()
                    .filter(|item| item.local_sheet.is_none())
                    .copied()
                    .collect()
            };
            if chosen.len() != 1 {
                return NameResolution::Untraceable;
            }
            let definition = chosen[0];
            let scope_index = definition.local_sheet.unwrap_or(owner_index);
            let scope_key = self
                .sheet_keys
                .get(scope_index)
                .map_or(owner_key, String::as_str);
            return resolve_defined_value(&definition.value, self, scope_key);
        }
        let model_matches: Vec<&NamedRange> = self
            .model_names
            .iter()
            .filter(|item| item.name.eq_ignore_ascii_case(&name_ref.name))
            .collect();
        if model_matches.is_empty() {
            return NameResolution::Unknown;
        }
        let local: Vec<&NamedRange> = model_matches
            .iter()
            .filter(|item| item.worksheet_index == Some(visible_sheet))
            .copied()
            .collect();
        let workbook: Vec<&NamedRange> = model_matches
            .iter()
            .filter(|item| {
                item.worksheet_index.is_none()
                    && (item.scope.trim().is_empty() || item.scope.eq_ignore_ascii_case("workbook"))
            })
            .copied()
            .collect();
        let chosen = if !local.is_empty() { local } else { workbook };
        if chosen.len() != 1 {
            return NameResolution::Untraceable;
        }
        let range = chosen[0];
        match range.worksheet_index {
            Some(index) if index < self.sheet_keys.len() => NameResolution::Range(RangeBox {
                sheet_key: self.sheet_keys[index].clone(),
                min_row: range.start_row.min(range.end_row),
                max_row: range.start_row.max(range.end_row),
                min_col: range.start_col.min(range.end_col),
                max_col: range.start_col.max(range.end_col),
            }),
            _ => NameResolution::Untraceable,
        }
    }

    pub(crate) fn resolve_table(
        &self,
        name: Option<&str>,
        owner_key: &str,
        owner_row: u32,
        owner_col: u32,
    ) -> TableResolution {
        let matches: Vec<&TableRange> = match name {
            Some(name) => self
                .tables
                .iter()
                .filter(|table| table.name.eq_ignore_ascii_case(name))
                .collect(),
            None => self
                .tables
                .iter()
                .filter(|table| table.range.contains(owner_key, owner_row, owner_col))
                .collect(),
        };
        if matches.len() == 1 {
            TableResolution::Range(matches[0].range.clone())
        } else {
            TableResolution::Untraceable
        }
    }
}

fn resolve_defined_value(
    value: &str,
    context: &DerivedContext,
    default_sheet: &str,
) -> NameResolution {
    let trimmed = value.trim();
    let expression = trimmed.strip_prefix('=').unwrap_or(trimmed).trim();
    if expression.is_empty() || expression.starts_with('#') {
        return NameResolution::Constant;
    }
    if let Some(range) = parse_range_expression(expression, context, default_sheet) {
        return NameResolution::Range(range);
    }
    if expression.starts_with('"')
        && expression.ends_with('"')
        && expression.len() >= 2
    {
        return NameResolution::Constant;
    }
    if expression.eq_ignore_ascii_case("TRUE") || expression.eq_ignore_ascii_case("FALSE") {
        return NameResolution::Constant;
    }
    if expression.parse::<f64>().is_ok() {
        return NameResolution::Constant;
    }
    NameResolution::Untraceable
}

fn parse_range_expression(
    expression: &str,
    context: &DerivedContext,
    default_sheet: &str,
) -> Option<RangeBox> {
    let (sheet_name, cell_part) = split_sheet_prefix(expression)?;
    if cell_part.is_empty()
        || cell_part
            .chars()
            .any(|ch| ch.is_whitespace() || "(){}[],\"+-*/^&=<>".contains(ch))
    {
        return None;
    }
    let mut parts = cell_part.split(':');
    let first = parse_cell_ref(parts.next()?)?;
    let second = match parts.next() {
        Some(part) => parse_cell_ref(part)?,
        None => first,
    };
    if parts.next().is_some() {
        return None;
    }
    let sheet_key = match sheet_name {
        Some(name) => {
            let index = context.sheet_indices.get(&name.to_ascii_lowercase())?;
            context.sheet_keys.get(*index)?.clone()
        }
        None => default_sheet.to_string(),
    };
    Some(RangeBox {
        sheet_key,
        min_row: first.0.min(second.0),
        max_row: first.0.max(second.0),
        min_col: first.1.min(second.1),
        max_col: first.1.max(second.1),
    })
}

fn split_sheet_prefix(expression: &str) -> Option<(Option<String>, &str)> {
    let trimmed = expression.trim();
    if let Some(rest) = trimmed.strip_prefix('\'') {
        let mut name = String::new();
        let mut chars = rest.char_indices().peekable();
        while let Some((index, ch)) = chars.next() {
            if ch == '\'' {
                if chars.peek().is_some_and(|(_, next)| *next == '\'') {
                    chars.next();
                    name.push('\'');
                    continue;
                }
                let after = rest[index + 1..].trim_start();
                let after = after.strip_prefix('!')?;
                return Some((Some(name), after.trim()));
            }
            name.push(ch);
        }
        None
    } else if let Some(position) = trimmed.find('!') {
        let sheet = trimmed[..position].trim();
        if sheet.is_empty() {
            return None;
        }
        Some((Some(sheet.to_string()), trimmed[position + 1..].trim()))
    } else {
        Some((None, trimmed))
    }
}
