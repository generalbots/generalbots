use regex::Regex;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
enum Cell {
    Num(f64),
    Text(String),
}

impl Cell {
    fn raw(&self) -> String {
        match self {
            Cell::Num(value) => {
                if value.fract() == 0.0 {
                    format!("{}", *value as i64)
                } else {
                    format!("{value}")
                }
            }
            Cell::Text(text) => text.clone(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Env {
    active: BTreeMap<String, Cell>,
    other: BTreeMap<String, Cell>,
}

impl Env {
    pub fn new() -> Self {
        let mut active = BTreeMap::new();
        active.insert("0,0".to_string(), Cell::Num(10.0));
        active.insert("1,0".to_string(), Cell::Num(20.0));
        active.insert("99,99".to_string(), Cell::Text("text".to_string()));
        let mut other = BTreeMap::new();
        other.insert("0,0".to_string(), Cell::Num(900.0));
        other.insert("1,0".to_string(), Cell::Num(800.0));
        other.insert("0,1".to_string(), Cell::Num(5.0));
        other.insert("1,1".to_string(), Cell::Num(6.0));
        Self { active, other }
    }

    pub fn set_active(&mut self, row: usize, col: usize, value: f64) {
        self.active.insert(format!("{row},{col}"), Cell::Num(value));
    }

    fn cell(&self, sheet: Option<&str>, row: usize, col: usize) -> String {
        let key = format!("{row},{col}");
        let wanted = sheet.map(|name| name.trim().to_lowercase());
        let source = match wanted.as_deref() {
            None => &self.active,
            Some("active") => &self.active,
            Some("other sheet") => &self.other,
            Some(_) => return String::new(),
        };
        source.get(&key).map(|cell| cell.raw()).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub row: usize,
    pub col: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Range {
    pub sheet: Option<String>,
    pub start: Point,
    pub end: Point,
}

fn parse_ref(raw: &str) -> Option<Point> {
    let cleaned: String = raw.trim().chars().filter(|ch| *ch != '$').collect();
    let rx = Regex::new(r"^([A-Za-z]{1,3})([0-9]+)$").ok()?;
    let caps = rx.captures(&cleaned)?;
    let letters = caps.get(1)?.as_str().to_uppercase();
    let mut col = 0usize;
    for byte in letters.bytes() {
        col = col * 26 + (byte as usize - 64);
    }
    let row: usize = caps.get(2)?.as_str().parse().ok()?;
    if row < 1 || col > 16384 {
        return None;
    }
    Some(Point { row: row - 1, col: col - 1 })
}

fn split_sheet_prefix(text: &str) -> Option<(Option<String>, String)> {
    let raw = text.trim();
    if raw.starts_with('\'') {
        let chars: Vec<char> = raw.chars().collect();
        let mut name = String::new();
        let mut index = 1usize;
        let mut closed = false;
        while index < chars.len() {
            if chars[index] == '\'' && chars.get(index + 1) == Some(&'\'') {
                name.push('\'');
                index += 2;
                continue;
            }
            if chars[index] == '\'' {
                closed = true;
                break;
            }
            name.push(chars[index]);
            index += 1;
        }
        if !closed {
            return None;
        }
        let rest: String = chars[index + 1..].iter().collect();
        let rest = rest.trim();
        let rest = rest.strip_prefix('!')?;
        return Some((Some(name), rest.to_string()));
    }
    match raw.find('!') {
        Some(bang) => Some((Some(raw[..bang].trim().to_string()), raw[bang + 1..].to_string())),
        None => Some((None, raw.to_string())),
    }
}

pub fn parse_range(text: &str) -> Option<Range> {
    let (sheet, refs) = split_sheet_prefix(text)?;
    let parts: Vec<&str> = refs.split(':').collect();
    if parts.len() != 2 {
        return None;
    }
    let start = parse_ref(parts[0])?;
    let end = parse_ref(parts[1])?;
    Some(Range {
        sheet,
        start: Point { row: start.row.min(end.row), col: start.col.min(end.col) },
        end: Point { row: start.row.max(end.row), col: start.col.max(end.col) },
    })
}

fn split_areas(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut areas = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    let mut index = 0usize;
    while index < chars.len() {
        let ch = chars[index];
        if ch == '\'' {
            if in_quotes && chars.get(index + 1) == Some(&'\'') {
                index += 2;
                continue;
            }
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            areas.push(chars[start..index].iter().collect::<String>());
            start = index + 1;
        }
        index += 1;
    }
    areas.push(chars[start..].iter().collect::<String>());
    areas
        .into_iter()
        .map(|area| area.trim().to_string())
        .filter(|area| !area.is_empty())
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Series {
    pub label: String,
    pub data: Vec<Option<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Bound {
    pub labels: Vec<String>,
    pub series: Vec<Series>,
}

fn is_numeric(value: &str) -> bool {
    !value.is_empty() && value.parse::<f64>().map(|n| n.is_finite()).unwrap_or(false)
}

fn bind_single(env: &Env, text: &str) -> Bound {
    let Some(range) = parse_range(text) else {
        return Bound { labels: Vec::new(), series: Vec::new() };
    };
    let label_column_is_data = if range.start.col == range.end.col {
        true
    } else {
        let mut flag = true;
        for r in (range.start.row + 1)..=range.end.row {
            let value = env.cell(range.sheet.as_deref(), r, range.start.col);
            if !value.is_empty() && !is_numeric(&value) {
                flag = false;
                break;
            }
        }
        flag
    };
    let first_data_col = range.start.col + if label_column_is_data { 0 } else { 1 };
    if first_data_col > range.end.col {
        return Bound { labels: Vec::new(), series: Vec::new() };
    }
    let first_row_has_header = (first_data_col..=range.end.col).any(|c| {
        let value = env.cell(range.sheet.as_deref(), range.start.row, c);
        !value.is_empty() && !is_numeric(&value)
    });
    let first_data_row = range.start.row + if first_row_has_header { 1 } else { 0 };
    let mut labels = Vec::new();
    let mut rows: Vec<Vec<Option<f64>>> = Vec::new();
    for r in first_data_row..=range.end.row {
        if label_column_is_data {
            labels.push((r + 1).to_string());
        } else {
            let raw = env.cell(range.sheet.as_deref(), r, range.start.col);
            labels.push(if raw.is_empty() { (r + 1).to_string() } else { raw });
        }
        let mut row = Vec::new();
        for c in first_data_col..=range.end.col {
            let raw = env.cell(range.sheet.as_deref(), r, c);
            let numeric = raw.parse::<f64>().ok().filter(|value| value.is_finite());
            row.push(if raw.is_empty() { None } else { numeric });
        }
        rows.push(row);
    }
    let mut series = Vec::new();
    for c in first_data_col..=range.end.col {
        let header = if first_row_has_header {
            env.cell(range.sheet.as_deref(), range.start.row, c)
        } else {
            String::new()
        };
        let data = rows.iter().map(|row| row[c - first_data_col]).collect();
        series.push(Series { label: header, data });
    }
    Bound { labels, series }
}

pub fn bind_range(env: &Env, text: &str) -> Bound {
    let areas = split_areas(text);
    if areas.len() > 1 {
        let mut combined = Bound { labels: Vec::new(), series: Vec::new() };
        for area in areas {
            let part = bind_single(env, &area);
            let numeric: Vec<Series> = part
                .series
                .into_iter()
                .filter(|series| series.data.iter().any(|value| value.is_some()))
                .collect();
            if numeric.is_empty() {
                continue;
            }
            combined.series.extend(numeric);
            if combined.labels.is_empty() && !part.labels.is_empty() {
                combined.labels = part.labels;
            }
        }
        return combined;
    }
    bind_single(env, text)
}

fn parse_series_range(text: &str) -> Option<Range> {
    if let Some(range) = parse_range(text) {
        return Some(range);
    }
    let (sheet, refs) = split_sheet_prefix(text.trim())?;
    if refs.split(':').count() != 1 {
        return None;
    }
    let cell = parse_ref(&refs)?;
    Some(Range { sheet, start: cell.clone(), end: cell })
}

fn series_range_values(env: &Env, text: &str) -> Vec<Option<f64>> {
    let mut values = Vec::new();
    for area in split_areas(text) {
        let Some(range) = parse_series_range(&area) else {
            continue;
        };
        for r in range.start.row..=range.end.row {
            for c in range.start.col..=range.end.col {
                let raw = env.cell(range.sheet.as_deref(), r, c);
                if let Ok(number) = raw.parse::<f64>() {
                    if raw != "" && number.is_finite() {
                        values.push(Some(number));
                    }
                }
            }
        }
    }
    values
}

pub fn series_range_labels(env: &Env, text: &str) -> Vec<String> {
    let mut labels = Vec::new();
    for area in split_areas(text) {
        let Some(range) = parse_series_range(&area) else {
            continue;
        };
        for r in range.start.row..=range.end.row {
            for c in range.start.col..=range.end.col {
                let raw = env.cell(range.sheet.as_deref(), r, c);
                if !raw.is_empty() {
                    labels.push(raw);
                }
            }
        }
    }
    labels
}

pub fn model(env: &Env, def: &Value) -> Vec<Series> {
    let definitions = def
        .get("definition")
        .and_then(|value| value.get("series"))
        .and_then(|value| value.as_array());
    if let Some(definitions) = definitions {
        if !definitions.is_empty() {
            let datasets = def.get("datasets").and_then(|value| value.as_array());
            let mut series = Vec::new();
            for (index, item) in definitions.iter().enumerate() {
                let existing = datasets.and_then(|items| items.get(index));
                let mut data: Vec<Option<f64>> = item
                    .get("values_ref")
                    .and_then(|value| value.as_str())
                    .map(|text| series_range_values(env, text))
                    .unwrap_or_default();
                if data.is_empty() {
                    if let Some(values) = item.get("values").and_then(|v| v.as_array()) {
                        data = values.iter().filter_map(|v| v.as_f64()).map(Some).collect();
                    }
                }
                if data.is_empty() {
                    if let Some(existing) = existing {
                        if let Some(values) = existing.get("data").and_then(|v| v.as_array()) {
                            data = values.iter().filter_map(|v| v.as_f64()).map(Some).collect();
                        }
                    }
                }
                if data.is_empty() {
                    continue;
                }
                let label = item
                    .get("name")
                    .and_then(|v| v.as_str())
                    .or_else(|| existing.and_then(|e| e.get("label")).and_then(|v| v.as_str()))
                    .unwrap_or("")
                    .to_string();
                series.push(Series { label, data });
            }
            return series;
        }
    }
    if let Some(data_range) = def.get("data_range").and_then(|v| v.as_str()) {
        let bound = bind_range(env, data_range);
        let live: Vec<Series> = bound
            .series
            .into_iter()
            .filter(|series| series.data.iter().any(|value| value.is_some()))
            .collect();
        if !live.is_empty() {
            let datasets = def.get("datasets").and_then(|v| v.as_array());
            match datasets {
                Some(datasets) if !datasets.is_empty() => {
                    if live.len() != datasets.len() {
                        return Vec::new();
                    }
                    return live
                        .into_iter()
                        .enumerate()
                        .map(|(index, series)| {
                            let existing = datasets.get(index);
                            let label = existing
                                .and_then(|v| v.get("label"))
                                .and_then(|v| v.as_str())
                                .filter(|text| !text.is_empty())
                                .unwrap_or(series.label.as_str())
                                .to_string();
                            Series { label, data: series.data }
                        })
                        .collect();
                }
                _ => return live,
            }
        }
    }
    def.get("datasets")
        .and_then(|v| v.as_array())
        .map(|datasets| {
            datasets
                .iter()
                .map(|dataset| Series {
                    label: dataset
                        .get("label")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    data: dataset
                        .get("data")
                        .and_then(|v| v.as_array())
                        .map(|values| values.iter().map(|v| v.as_f64()).collect())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}
