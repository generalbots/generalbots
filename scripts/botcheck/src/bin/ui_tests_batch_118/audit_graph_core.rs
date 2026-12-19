use regex::Regex;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashSet};

pub const MAX_RANGE_CELLS: i64 = 4000;
pub const MAX_GRAPH_CELLS: usize = 250_000;
pub const MAX_CYCLES: usize = 40;
pub const CYCLE_BUDGET: usize = 200_000;

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedId {
    pub sheet_idx: i64,
    pub row: i64,
    pub col: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedRef {
    pub sheet_name: String,
    pub sheet_idx: i64,
    pub row: i64,
    pub col: i64,
    pub ref_str: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RefItem {
    pub sheet_name: String,
    pub row: i64,
    pub col: i64,
    pub end_row: i64,
    pub end_col: i64,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub id: String,
    pub sheet_idx: i64,
    pub sheet_name: String,
    pub row: i64,
    pub col: i64,
    pub ref_str: String,
    pub value: Value,
    pub formula: String,
    pub comment: String,
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetInfo {
    pub index: usize,
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub sheets: Vec<SheetInfo>,
    pub cells: BTreeMap<String, Cell>,
    pub precedents: BTreeMap<String, Vec<String>>,
    pub dependents: BTreeMap<String, Vec<String>>,
    pub links: usize,
    pub formula_count: usize,
    pub iterative: bool,
    pub truncated: bool,
}

#[derive(Clone, Debug)]
pub struct TraceNode {
    pub id: String,
    pub level: i64,
    pub ref_str: String,
    pub sheet_idx: i64,
    pub sheet_name: String,
    pub formula: String,
    pub value: Value,
    pub missing: bool,
}

#[derive(Clone, Debug)]
pub struct TraceResult {
    pub nodes: Vec<TraceNode>,
    pub levels: i64,
    pub truncated: bool,
}

pub fn as_obj(value: &Value) -> Option<&Map<String, Value>> {
    match value {
        Value::Object(map) => Some(map),
        _ => None,
    }
}

pub fn arr_of<'a>(value: Option<&'a Value>) -> &'a [Value] {
    match value {
        Some(Value::Array(items)) => items.as_slice(),
        _ => &[],
    }
}

pub fn js_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        other => other.to_string(),
    }
}

pub fn text_at(map: &Map<String, Value>, key: &str) -> String {
    match map.get(key) {
        Some(value) => js_text(value),
        None => String::new(),
    }
}

pub fn col_idx(letters: &str) -> i64 {
    let name: String = letters
        .to_uppercase()
        .chars()
        .filter(|ch| *ch != '$')
        .collect();
    let mut n: i64 = 0;
    for ch in name.chars() {
        let code = ch as u32;
        if !(65..=90).contains(&code) {
            break;
        }
        n = n * 26 + (code as i64 - 64);
    }
    n - 1
}

pub fn col_name(mut idx: i64) -> String {
    if idx < 0 {
        idx = 0;
    }
    let mut n = idx + 1;
    let mut out = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        out.insert(0, (65 + rem) as u8 as char);
        n = (n - 1) / 26;
    }
    out
}

pub fn cell_id(sheet_idx: i64, row: i64, col: i64) -> String {
    format!("{sheet_idx}:{row},{col}")
}

pub fn parse_id(id: &str) -> ParsedId {
    let mut parts = id.split(':');
    let sheet_idx = parts
        .next()
        .and_then(|p| p.parse::<i64>().ok())
        .unwrap_or(0);
    let xy_part = parts.next().unwrap_or("");
    let mut xy = xy_part.split(',');
    let row = xy
        .next()
        .and_then(|p| p.parse::<i64>().ok())
        .unwrap_or(0);
    let col = xy
        .next()
        .and_then(|p| p.parse::<i64>().ok())
        .unwrap_or(0);
    ParsedId { sheet_idx, row, col }
}

pub fn sheet_index(sheets: &[Value], name: &str) -> i64 {
    if name.is_empty() {
        return -1;
    }
    let wanted = name.to_lowercase();
    for (index, sheet) in sheets.iter().enumerate() {
        let sheet_name = as_obj(sheet).map(|m| text_at(m, "name")).unwrap_or_default();
        if sheet_name.to_lowercase() == wanted {
            return index as i64;
        }
    }
    -1
}

pub fn ref_of(sheet_idx: i64, row: i64, col: i64, sheets: &[Value]) -> String {
    let base = format!("{}{}", col_name(col), row + 1);
    let name = if sheet_idx >= 0 {
        sheets
            .get(sheet_idx as usize)
            .and_then(as_obj)
            .map(|m| text_at(m, "name"))
            .unwrap_or_default()
    } else {
        String::new()
    };
    if name.is_empty() {
        base
    } else {
        format!("{name}!{base}")
    }
}

pub fn parse_ref(value: &str, sheets: &[Value]) -> Option<ParsedRef> {
    let raw = value.trim().replace('$', "");
    let rx = match Regex::new(
        r"^(?:(?:'((?:[^']|'')+)'|([A-Za-z_][A-Za-z0-9_. -]*))!)?([A-Za-z]{1,3})([1-9][0-9]{0,6})$",
    ) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad parseRef regex: {error}");
            return None;
        }
    };
    let caps = match rx.captures(&raw) {
        Some(caps) => caps,
        None => return None,
    };
    let name = match caps.get(1) {
        Some(m) => m.as_str().replace("''", "'"),
        None => caps.get(2).map(|m| m.as_str().to_string()).unwrap_or_default(),
    };
    let row = match caps.get(4).and_then(|m| m.as_str().parse::<i64>().ok()) {
        Some(value) => value - 1,
        None => return None,
    };
    let col = col_idx(caps.get(3).map(|m| m.as_str()).unwrap_or(""));
    if row < 0 || col < 0 {
        return None;
    }
    let index = if name.is_empty() {
        0
    } else {
        sheet_index(sheets, &name)
    };
    let ref_str = format!("{}{}", col_name(col), row + 1);
    Some(ParsedRef {
        sheet_name: name,
        sheet_idx: index,
        row,
        col,
        ref_str,
    })
}

fn mask_strings(formula: &str) -> String {
    let chars: Vec<char> = formula.chars().collect();
    let mut out = chars.clone();
    let mut quoted = false;
    let mut i = 0;
    while i < chars.len() {
        if quoted {
            if chars[i] == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    out[i] = ' ';
                    out[i + 1] = ' ';
                    i += 2;
                    continue;
                }
                quoted = false;
            }
            out[i] = ' ';
            i += 1;
            continue;
        }
        if chars[i] == '"' {
            quoted = true;
            out[i] = ' ';
        }
        i += 1;
    }
    out.into_iter().collect()
}

pub fn extract_refs(formula: &str) -> Vec<RefItem> {
    let src = mask_strings(formula);
    let rx = match Regex::new(
        r"((?:'(?:[^']|'')+'|[A-Za-z_][A-Za-z0-9_. ]*)!)?(\$?[A-Za-z]{1,3}\$?[1-9][0-9]{0,6})(?::(\$?[A-Za-z]{1,3}\$?[1-9][0-9]{0,6}))?",
    ) {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad REF_RE: {error}");
            return Vec::new();
        }
    };
    let cell_rx = match Regex::new(r"^([A-Za-z]+)([1-9][0-9]*)$") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad cell regex: {error}");
            return Vec::new();
        }
    };
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    for caps in rx.captures_iter(&src) {
        let whole = match caps.get(0) {
            Some(m) => m,
            None => continue,
        };
        let before = src[..whole.start()].chars().last();
        if let Some(ch) = before {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '$') {
                continue;
            }
        }
        let after = src[whole.end()..].chars().next();
        if let Some(ch) = after {
            if ch == '(' || ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | '$') {
                continue;
            }
        }
        let prefix = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let name = if prefix.is_empty() {
            String::new()
        } else {
            prefix
                .trim_end_matches('!')
                .trim_matches('\'')
                .replace("''", "'")
        };
        let raw_first = caps.get(2).map(|m| m.as_str()).unwrap_or("").replace('$', "");
        let first = match cell_rx.captures(&raw_first) {
            Some(c) => c,
            None => continue,
        };
        let row = match first.get(2).and_then(|m| m.as_str().parse::<i64>().ok()) {
            Some(value) => value - 1,
            None => continue,
        };
        let col = col_idx(first.get(1).map(|m| m.as_str()).unwrap_or(""));
        let end_parts = match caps.get(3) {
            Some(m) => {
                let raw_end = m.as_str().replace('$', "");
                match cell_rx.captures(&raw_end) {
                    Some(c) => Some((
                        c.get(2)
                            .and_then(|n| n.as_str().parse::<i64>().ok())
                            .unwrap_or(0)
                            - 1,
                        col_idx(c.get(1).map(|n| n.as_str()).unwrap_or("")),
                    )),
                    None => None,
                }
            }
            None => None,
        };
        let (end_row, end_col) = end_parts.unwrap_or((-1, -1));
        if row < 0 || col < 0 {
            continue;
        }
        let key = format!("{name}|{row},{col}|{end_row},{end_col}");
        if !seen.insert(key) {
            continue;
        }
        found.push(RefItem {
            sheet_name: name,
            row,
            col,
            end_row,
            end_col,
            text: whole.as_str().to_string(),
        });
    }
    found
}

pub fn iterative_flag(raw: &Value) -> bool {
    let empty = Map::new();
    let book = as_obj(raw).unwrap_or(&empty);
    let calc_value = book
        .get("calculation")
        .or_else(|| book.get("calc"))
        .or_else(|| book.get("settings"));
    let calculation = calc_value.and_then(as_obj).unwrap_or(&empty);
    let keys = [
        "iterate",
        "iterative",
        "iterativeCalculation",
        "iterative_calculation",
        "enableIterative",
    ];
    for key in keys {
        if calculation.get(key) == Some(&Value::Bool(true))
            || book.get(key) == Some(&Value::Bool(true))
        {
            return true;
        }
    }
    false
}
