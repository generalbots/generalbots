pub const THRESHOLD: f64 = 0.85;
pub const MAX_FILES: usize = 12;
pub const MAX_OVERRIDES: usize = 200;
pub const FIXED_ISO: &str = "2026-03-20T12:00:00.000Z";
pub const TYPES: &[&str] = &["text", "number", "date", "currency"];

pub use super::ingest_fixture::{
    cell, flagged_cell, simulate_parse, Cell, Column, Parse, Structure,
};

#[derive(Clone, Debug, PartialEq)]
pub struct ProfileColumns {
    pub date: i32,
    pub description: i32,
    pub debit: i32,
    pub credit: i32,
    pub balance: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub kind: String,
    pub columns: ProfileColumns,
}

pub fn col_name(index: i32) -> String {
    let mut value = index.max(0) as i64 + 1;
    let mut out = String::new();
    while value > 0 {
        let remainder = (value - 1) % 26;
        out.insert(0, ((65 + remainder) as u8) as char);
        value = (value - 1) / 26;
    }
    out
}

pub fn cell_label(parse: Option<&Parse>, row: usize, col: i32) -> String {
    let present = match parse {
        Some(parse) => parse.rows.get(row).is_some(),
        None => false,
    };
    if !present {
        return "?".to_string();
    }
    format!("{}{}", col_name(col), row + 1)
}

pub fn cell_at(parse: Option<&Parse>, row: usize, col: usize) -> Option<&Cell> {
    let parse = parse?;
    parse.rows.get(row).and_then(|line| line.get(col))
}

pub fn is_low(cell_value: Option<&Cell>) -> bool {
    match cell_value {
        Some(item) => !item.confidence.is_finite() || item.confidence < THRESHOLD,
        None => false,
    }
}

pub fn is_unreadable(cell_value: Option<&Cell>) -> bool {
    match cell_value {
        Some(item) => item.unreadable,
        None => false,
    }
}

pub fn cell_key(file_id: &str, row: usize, col: usize) -> String {
    format!("{file_id}:{row}:{col}")
}

pub fn to_number(value: Option<&str>) -> Option<f64> {
    let raw = match value {
        Some(text) => text,
        None => "",
    };
    let chars: Vec<char> = raw
        .chars()
        .filter(|ch| ch.is_ascii_digit() || *ch == '.' || *ch == ',' || *ch == '-')
        .collect();
    let mut stage1: Vec<char> = Vec::new();
    let mut index = 0usize;
    while index < chars.len() {
        let current = chars[index];
        if (current == '.' || current == ',') && index + 4 <= chars.len() {
            let d1 = chars[index + 1].is_ascii_digit();
            let d2 = chars[index + 2].is_ascii_digit();
            let d3 = chars[index + 3].is_ascii_digit();
            let boundary = index + 4 == chars.len()
                || chars[index + 4] == '.'
                || chars[index + 4] == ',';
            if d1 && d2 && d3 && boundary {
                index += 1;
                continue;
            }
        }
        stage1.push(current);
        index += 1;
    }
    if let Some(pos) = stage1.iter().rposition(|ch| *ch == ',') {
        let suffix_len = stage1.len() - pos - 1;
        if (1..=2).contains(&suffix_len)
            && stage1[pos + 1..].iter().all(|ch| ch.is_ascii_digit())
        {
            stage1[pos] = '.';
        }
    }
    let cleaned: String = stage1
        .into_iter()
        .filter(|ch| *ch != ',')
        .collect();
    if cleaned.is_empty() || cleaned == "-" {
        return None;
    }
    match cleaned.parse::<f64>() {
        Ok(number) if number.is_finite() => Some(number),
        _ => None,
    }
}

pub fn one_of(value: Option<&str>, allowed: &[&str], fallback: &str) -> String {
    match value {
        Some(text) if allowed.contains(&text) => text.to_string(),
        _ => fallback.to_string(),
    }
}

pub fn detect_profile(parse: Option<&Parse>) -> Profile {
    let parse = match parse {
        Some(parse) if !parse.columns.is_empty() => parse,
        _ => {
            return Profile {
                kind: "generic".to_string(),
                columns: ProfileColumns {
                    date: -1,
                    description: -1,
                    debit: -1,
                    credit: -1,
                    balance: -1,
                },
            }
        }
    };
    let names: Vec<String> = parse
        .columns
        .iter()
        .map(|column| column.header.to_lowercase())
        .collect();
    let find = |patterns: &[&str]| -> i32 {
        for pattern in patterns {
            for (index, name) in names.iter().enumerate() {
                if name.contains(pattern) {
                    return index as i32;
                }
            }
        }
        -1
    };
    let found = ProfileColumns {
        date: find(&["date", "data"]),
        description: find(&["description", "detail", "descri"]),
        debit: find(&["debit", "withdraw", "saida"]),
        credit: find(&["credit", "deposit", "entrada"]),
        balance: find(&["balance", "saldo"]),
    };
    let bank = found.date >= 0
        && found.description >= 0
        && found.balance >= 0
        && (found.debit >= 0 || found.credit >= 0);
    Profile {
        kind: if bank { "bank" } else { "generic" }.to_string(),
        columns: found,
    }
}

pub fn is_data_row(parse: &Parse, row: usize) -> bool {
    if row == 0 || parse.rows.get(row).is_none() {
        return false;
    }
    for item in &parse.structures {
        if item.row == row
            && (item.kind == "subtotal" || item.kind == "repeated-header")
        {
            return false;
        }
    }
    true
}

pub fn structure_for(parse: &Parse, row: usize, col: usize) -> Option<&Structure> {
    for item in &parse.structures {
        if item.row != row {
            continue;
        }
        if item.kind == "merged" && col >= item.col && col < item.col + item.col_span {
            return Some(item);
        }
        if item.kind != "merged" && col == item.col {
            return Some(item);
        }
    }
    None
}

pub fn reviewable_cells(parse: Option<&Parse>) -> Vec<(usize, usize)> {
    let parse = match parse {
        Some(parse) => parse,
        None => return Vec::new(),
    };
    let mut out = Vec::new();
    for (row_index, row) in parse.rows.iter().enumerate() {
        for (col_index, item) in row.iter().enumerate() {
            if is_low(Some(item)) || is_unreadable(Some(item)) {
                out.push((row_index, col_index));
            }
        }
    }
    out
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn type_label(kind: &str) -> &'static str {
    match kind {
        "text" => "Text",
        "number" => "Number",
        "date" => "Date",
        "currency" => "Currency",
        _ => "Text",
    }
}
