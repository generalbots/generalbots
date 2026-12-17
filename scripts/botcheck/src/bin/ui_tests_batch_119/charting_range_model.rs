use super::charting_model::{is_numeric_value, js_fmt, js_number, value_text};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct ParsedRange {
    pub sheet: Option<String>,
    pub start_row: i64,
    pub start_col: i64,
    pub end_row: i64,
    pub end_col: i64,
}

pub fn parse_ref(ref_text: &str) -> Option<(i64, i64)> {
    let cleaned = ref_text.replace('$', "");
    let trimmed = cleaned.trim();
    let mut letters = String::new();
    let mut digits = String::new();
    for ch in trimmed.chars() {
        if ch.is_ascii_alphabetic() && digits.is_empty() && letters.len() < 3 {
            letters.push(ch.to_ascii_uppercase());
        } else if ch.is_ascii_digit() {
            digits.push(ch);
        } else {
            return None;
        }
    }
    if letters.is_empty() || digits.is_empty() {
        return None;
    }
    let mut col: i64 = 0;
    for ch in letters.chars() {
        col = col * 26 + (ch as i64 - 64);
    }
    let row: i64 = digits.parse().ok()?;
    if row < 1 || col > 16384 {
        return None;
    }
    Some((row - 1, col - 1))
}

fn split_sheet_prefix(raw: &str) -> Option<(Option<String>, String)> {
    let trimmed = raw.trim();
    if trimmed.starts_with('\'') {
        let mut name = String::new();
        let mut chars = trimmed.chars().peekable();
        chars.next();
        let mut closed = false;
        while let Some(ch) = chars.next() {
            if ch == '\'' {
                if chars.peek() == Some(&'\'') {
                    chars.next();
                    name.push('\'');
                    continue;
                }
                closed = true;
                break;
            }
            name.push(ch);
        }
        if !closed {
            return None;
        }
        let rest: String = chars.collect();
        let rest = rest.trim();
        if !rest.starts_with('!') {
            return None;
        }
        return Some((Some(name), rest[1..].to_string()));
    }
    match trimmed.find('!') {
        Some(index) => Some((
            Some(trimmed[..index].trim().to_string()),
            trimmed[index + 1..].to_string(),
        )),
        None => Some((None, trimmed.to_string())),
    }
}

pub fn parse_range(text: &str) -> Option<ParsedRange> {
    let (sheet, refs) = split_sheet_prefix(text)?;
    let parts: Vec<&str> = refs.split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let (start_row, start_col) = parse_ref(parts[0])?;
    let (end_row, end_col) = parse_ref(parts[1])?;
    Some(ParsedRange {
        sheet,
        start_row: start_row.min(end_row),
        start_col: start_col.min(end_col),
        end_row: start_row.max(end_row),
        end_col: start_col.max(end_col),
    })
}

#[derive(Clone, Default)]
pub struct Grid {
    pub cells: HashMap<String, Value>,
}

impl Grid {
    pub fn insert(&mut self, row: i64, col: i64, value: Value) {
        self.cells.insert(format!("{row},{col}"), value);
    }
}

fn cell_value(grid: &Grid, row: i64, col: i64) -> Value {
    match grid.cells.get(&format!("{row},{col}")) {
        Some(Value::Object(map)) => match map.get("value") {
            Some(value) if !value.is_null() => value.clone(),
            _ => match map.get("formula") {
                Some(Value::String(text)) if !text.is_empty() => Value::String(text.clone()),
                _ => Value::String(String::new()),
            },
        },
        Some(other) => other.clone(),
        None => Value::String(String::new()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoundSeries {
    pub label: String,
    pub data: Vec<Option<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoundRange {
    pub labels: Vec<String>,
    pub series: Vec<BoundSeries>,
}

pub fn bind_range(grid: &Grid, text: &str) -> BoundRange {
    let range = match parse_range(text) {
        Some(range) => range,
        None => return BoundRange { labels: Vec::new(), series: Vec::new() },
    };
    let row_count = (range.end_row - range.start_row + 1) as usize;
    let mut label_column_is_data = range.start_col == range.end_col;
    if !label_column_is_data {
        label_column_is_data = true;
        for row in (range.start_row + 1)..=range.end_row {
            let value = cell_value(grid, row, range.start_col);
            if value_text(&value) != "" && !is_numeric_value(&value) {
                label_column_is_data = false;
                break;
            }
        }
    }
    let first_data_col = if label_column_is_data { range.start_col } else { range.start_col + 1 };
    if first_data_col > range.end_col {
        return BoundRange { labels: Vec::new(), series: Vec::new() };
    }
    let mut first_row_has_header = false;
    for col in first_data_col..=range.end_col {
        let value = cell_value(grid, range.start_row, col);
        if value_text(&value) != "" && !is_numeric_value(&value) {
            first_row_has_header = true;
            break;
        }
    }
    let first_data_row = range.start_row + if first_row_has_header { 1 } else { 0 };
    let mut labels = Vec::new();
    let mut rows: Vec<Vec<Option<f64>>> = Vec::new();
    for row in first_data_row..=range.end_row {
        if label_column_is_data {
            labels.push((row + 1).to_string());
        } else {
            let raw = cell_value(grid, row, range.start_col);
            let text = value_text(&raw);
            labels.push(if text.is_empty() { (row + 1).to_string() } else { text });
        }
        let mut row_values = Vec::new();
        for col in first_data_col..=range.end_col {
            let raw = cell_value(grid, row, col);
            let text = value_text(&raw);
            let numeric = parse_js_number_text(&raw);
            row_values.push(if text.is_empty() || numeric.is_none() { None } else { numeric });
        }
        rows.push(row_values);
    }
    let mut series = Vec::new();
    for col in first_data_col..=range.end_col {
        let label = if first_row_has_header {
            value_text(&cell_value(grid, range.start_row, col))
        } else {
            String::new()
        };
        let data = rows
            .iter()
            .map(|row| row.get((col - first_data_col) as usize).copied().flatten())
            .collect();
        series.push(BoundSeries { label, data });
    }
    labels.truncate(row_count);
    BoundRange { labels, series }
}

fn parse_js_number_text(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64().filter(|v| v.is_finite()),
        Value::String(text) => {
            if text.is_empty() {
                None
            } else {
                text.parse::<f64>().ok().filter(|v| v.is_finite())
            }
        }
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub labels: Vec<String>,
    pub series: Vec<BoundSeries>,
    pub values: Vec<f64>,
    pub min: f64,
    pub max: f64,
    pub bounds_low: Option<f64>,
    pub bounds_high: Option<f64>,
    pub range: String,
}

pub fn model_from_range(grid: &Grid, range_text: &str, options: &Value) -> Model {
    let bound = bind_range(grid, range_text);
    let mut values = Vec::new();
    for series in &bound.series {
        for value in &series.data {
            if let Some(number) = value {
                values.push(*number);
            }
        }
    }
    let (min, max) = if values.is_empty() {
        (0.0, 0.0)
    } else {
        let mut min = values[0];
        let mut max = values[0];
        for value in &values {
            if *value < min {
                min = *value;
            }
            if *value > max {
                max = *value;
            }
        }
        (min, max)
    };
    let bounds_low = options.get("min").and_then(js_number).filter(|v| v.is_finite());
    let bounds_high = options.get("max").and_then(js_number).filter(|v| v.is_finite());
    Model {
        labels: bound.labels,
        series: bound.series,
        values,
        min,
        max,
        bounds_low,
        bounds_high,
        range: range_text.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Waterfall {
    pub rects: usize,
    pub connector_lines: usize,
    pub texts: Vec<String>,
    pub fills: Vec<&'static str>,
    pub finite: bool,
}

pub fn waterfall(values: &[Option<f64>], labels: &[&str], total_label: &str) -> Waterfall {
    let entries: Vec<(usize, f64)> = values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| (*value).map(|v| (index, v)))
        .filter(|(_, v)| v.is_finite())
        .collect();
    if entries.is_empty() {
        return Waterfall {
            rects: 0,
            connector_lines: 0,
            texts: Vec::new(),
            fills: Vec::new(),
            finite: true,
        };
    }
    let mut running = 0.0;
    let mut steps = Vec::new();
    for (_, delta) in &entries {
        let from = running;
        running += *delta;
        steps.push((from, running, *delta));
    }
    let mut texts: Vec<String> = entries
        .iter()
        .map(|(index, _)| match labels.get(*index) {
            Some(label) => (*label).to_string(),
            None => (index + 1).to_string(),
        })
        .collect();
    texts.push(total_label.to_string());
    let mut fills = Vec::new();
    for (_, _, delta) in &steps {
        let prefix = if *delta >= 0.0 { "+" } else { "" };
        texts.push(format!("{prefix}{}", js_fmt(*delta)));
        fills.push(if *delta >= 0.0 { "#009E73" } else { "#D55E00" });
    }
    texts.push(js_fmt(running));
    fills.push("#0072B2");
    Waterfall {
        rects: steps.len() + 1,
        connector_lines: steps.len().saturating_sub(1),
        texts,
        fills,
        finite: true,
    }
}

pub fn histogram(values: &[f64], bins: Option<f64>) -> Vec<usize> {
    if values.is_empty() {
        return Vec::new();
    }
    let requested = match bins {
        Some(value) if value.is_finite() && value.floor() != 0.0 => value.floor() as i64,
        _ => 6,
    };
    let count = requested.max(2).min(30) as usize;
    let mut low = values.iter().copied().fold(f64::INFINITY, f64::min);
    let mut high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    if high == low {
        low -= 1.0;
        high += 1.0;
    }
    let width = (high - low) / count as f64;
    let mut counts = vec![0usize; count];
    for value in values {
        let mut index = ((value - low) / width).floor() as i64;
        if index < 0 {
            index = 0;
        }
        if index >= count as i64 {
            index = count as i64 - 1;
        }
        counts[index as usize] += 1;
    }
    counts
}

pub fn alt_of(title: &str, chart_type: &str, count: usize, range: &str) -> String {
    let source = if range.is_empty() {
        String::new()
    } else {
        format!(" from {range}")
    };
    format!("{title}: {chart_type} chart with {count} values{source}.")
}
