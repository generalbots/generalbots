use std::collections::{BTreeMap, BTreeSet};

use super::forms_controls::Control;
use super::forms_model::FormsModel;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParsedCsv {
    pub headers: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MissingField {
    pub index: usize,
    pub label: String,
}

#[derive(Clone, Debug, Default)]
pub struct RunOutcome {
    pub text: String,
    pub count: usize,
    pub missing: Vec<MissingField>,
}

#[derive(Clone, Debug)]
pub struct MergeLoad {
    pub records: Vec<BTreeMap<String, String>>,
    pub headers: Vec<String>,
}

pub fn parse_csv(text: &str) -> ParsedCsv {
    let without_bom = match text.strip_prefix('\u{feff}') {
        Some(value) => value,
        None => text,
    };
    let source = without_bom.replace("\r\n", "\n").replace('\r', "\n");
    let chars: Vec<char> = source.chars().collect();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut ended = false;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if quoted {
            if ch == '"' {
                if chars.get(i + 1) == Some(&'"') {
                    cell.push('"');
                    i += 1;
                } else {
                    quoted = false;
                }
            } else {
                cell.push(ch);
            }
            i += 1;
            continue;
        }
        if ch == '"' && cell.is_empty() {
            quoted = true;
        } else if ch == ',' {
            row.push(std::mem::take(&mut cell));
            ended = false;
        } else if ch == '\n' {
            row.push(std::mem::take(&mut cell));
            if row.iter().any(|part| !part.trim().is_empty()) || ended {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
            ended = false;
        } else {
            cell.push(ch);
            ended = true;
        }
        i += 1;
    }
    if !cell.is_empty() || ended || !row.is_empty() {
        row.push(cell);
        if row.iter().any(|part| !part.trim().is_empty()) {
            rows.push(row);
        }
    }
    let mut parsed = ParsedCsv::default();
    if !rows.is_empty() {
        let first = rows.remove(0);
        parsed.headers = first
            .into_iter()
            .map(|part| part.trim().to_string())
            .collect();
        parsed.rows = rows;
    }
    parsed
}

pub fn validate_headers(headers: &[String]) -> Result<(), &'static str> {
    let names: Vec<String> = headers
        .iter()
        .map(|part| part.trim().to_string())
        .collect();
    if names.is_empty() {
        return Err("missing");
    }
    if names.iter().any(|name| name.is_empty()) {
        return Err("blank");
    }
    let mut seen = BTreeSet::new();
    for name in &names {
        if !seen.insert(name.to_lowercase()) {
            return Err("duplicate");
        }
    }
    Ok(())
}

pub fn to_records(parsed: &ParsedCsv) -> Vec<BTreeMap<String, String>> {
    parsed
        .rows
        .iter()
        .map(|row| {
            let mut record = BTreeMap::new();
            for (index, header) in parsed.headers.iter().enumerate() {
                let value = match row.get(index) {
                    Some(value) => value.clone(),
                    None => String::new(),
                };
                record.insert(header.clone(), value);
            }
            record
        })
        .collect()
}

pub fn auto_map(headers: &[String], fields: &[Control]) -> BTreeMap<String, String> {
    let mut mapping = BTreeMap::new();
    for header in headers {
        let needle = header.trim().to_lowercase();
        let mut matched = String::new();
        for field in fields {
            if field.label.trim().to_lowercase() == needle {
                matched = field.id.clone();
                break;
            }
        }
        mapping.insert(header.clone(), matched);
    }
    mapping
}

pub fn preview_record<'a, T>(records: &'a [T], index: i64) -> (i64, Option<&'a T>) {
    if records.is_empty() {
        return (0, None);
    }
    let max = records.len() as i64 - 1;
    let position = index.clamp(0, max);
    let record = records.get(position as usize);
    (position, record)
}

fn field_header<'a>(
    mapping: &'a BTreeMap<String, String>,
    field_id: &str,
) -> Option<&'a String> {
    for (name, mapped) in mapping {
        if mapped == field_id {
            return Some(name);
        }
    }
    None
}

fn field_label(field: &Control) -> String {
    if field.label.is_empty() {
        field.id.clone()
    } else {
        field.label.clone()
    }
}

pub fn merge_run(
    records: &[BTreeMap<String, String>],
    fields: &[Control],
    mapping: &BTreeMap<String, String>,
) -> RunOutcome {
    let mut chunks = Vec::new();
    let mut missing = Vec::new();
    for (record_index, record) in records.iter().enumerate() {
        let mut lines = Vec::new();
        for field in fields {
            let value = match field_header(mapping, &field.id) {
                Some(header) => match record.get(header) {
                    Some(value) => value.clone(),
                    None => String::new(),
                },
                None => String::new(),
            };
            let label = field_label(field);
            if field.required && value.trim().is_empty() {
                missing.push(MissingField {
                    index: record_index,
                    label: label.clone(),
                });
            }
            lines.push(format!("{label}: {value}"));
        }
        chunks.push(lines.join("\n"));
    }
    RunOutcome {
        text: chunks.join("\n\n"),
        count: records.len(),
        missing,
    }
}

pub fn merge_load(model: &mut FormsModel, text: &str) -> Result<MergeLoad, &'static str> {
    let parsed = parse_csv(text);
    validate_headers(&parsed.headers)?;
    let records = to_records(&parsed);
    model.state.csv_text = text.to_string();
    model.state.record_index = 0;
    model.state.mapping = auto_map(&parsed.headers, &model.state.controls);
    model.persist();
    Ok(MergeLoad {
        records,
        headers: parsed.headers,
    })
}
