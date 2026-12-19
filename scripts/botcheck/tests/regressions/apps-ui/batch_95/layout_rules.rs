use super::layout_geometry::Geometry;
use super::layout_pages::{KeepSettings, Page};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Footnote {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Line {
    pub id: String,
    pub kind: String,
    pub para_id: Option<String>,
    pub text: String,
    pub keep_with_next: bool,
    pub keep_group: Option<String>,
    pub table_row: bool,
    pub force_break: bool,
    pub force_section: bool,
    pub image_anchor: Option<String>,
    pub explicit_height: Option<f64>,
    pub footnote: Option<Footnote>,
}

pub fn fixed_lines(count: usize, prefix: &str) -> Vec<Line> {
    (0..count)
        .map(|index| {
            let id = format!("{prefix}{}", index + 1);
            Line {
                id: id.clone(),
                kind: "paragraph".to_string(),
                para_id: Some(id),
                text: format!("Line {}", index + 1),
                ..Line::default()
            }
        })
        .collect()
}

pub fn line_from_block(
    id: &str,
    block_type: &str,
    anchor: Option<&str>,
    text: &str,
) -> Line {
    let mut line = Line {
        id: id.to_string(),
        kind: "paragraph".to_string(),
        para_id: Some(id.to_string()),
        text: text.to_string(),
        ..Line::default()
    };
    match block_type {
        "heading" => {
            line.kind = "heading1".to_string();
            line.keep_with_next = true;
        }
        "list" => line.kind = "list".to_string(),
        "table" => {
            line.kind = "table-row".to_string();
            line.table_row = true;
        }
        "image" => {
            line.kind = "image".to_string();
            line.image_anchor = Some(match anchor { Some(value) => value.to_string(), None => "inline".to_string() });
        }
        "footnote-reference" => {
            line.kind = "footnote".to_string();
            line.footnote = Some(Footnote { id: id.to_string(), text: text.to_string() });
        }
        "page-break" => {
            line.kind = "page-break".to_string();
            line.force_break = true;
        }
        "section-break" => {
            line.kind = "section-break".to_string();
            line.force_section = true;
        }
        _ => {}
    }
    line
}

#[derive(Clone, Debug, PartialEq)]
pub struct Metrics {
    pub kind: String,
    pub height: f64,
    pub anchor: String,
    pub width: f64,
}

pub fn line_metrics(line: &Line, geometry: &Geometry) -> Metrics {
    let kind = if line.kind.is_empty() { "paragraph".to_string() } else { line.kind.clone() };
    let factor = match kind.as_str() {
        "heading1" => 1.6,
        "heading2" => 1.3,
        "heading3" => 1.15,
        "code" | "paragraph" | "list" | "image" | "table-row" => 1.0,
        "footnote" => 0.8,
        "page-break" => 0.0,
        _ => 1.0,
    };
    let anchor = if line.image_anchor.as_deref() == Some("float") {
        "float".to_string()
    } else {
        "inline".to_string()
    };
    let base = 27.0_f64.max(1.0);
    let mut height = match line.explicit_height {
        Some(value) if value >= 0.0 => value,
        _ => base * factor,
    };
    if anchor == "float" {
        height = 0.0;
    }
    Metrics { kind, height, anchor, width: geometry.column_width }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub line_index: usize,
    pub text: String,
    pub para_id: Option<String>,
    pub keep_with_next: bool,
    pub keep_group: Option<String>,
    pub table_row: bool,
    pub force_break: bool,
    pub metrics: Metrics,
    pub footnote: Option<Footnote>,
}

pub fn entry(id: &str, para_id: Option<&str>, height: f64) -> Entry {
    Entry {
        id: id.to_string(),
        line_index: 0,
        text: String::new(),
        para_id: para_id.map(|value| value.to_string()),
        keep_with_next: false,
        keep_group: None,
        table_row: false,
        force_break: false,
        metrics: Metrics {
            kind: "paragraph".to_string(),
            height,
            anchor: "inline".to_string(),
            width: 0.0,
        },
        footnote: None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub key: String,
    pub start: usize,
    pub ids: Vec<String>,
    pub end: usize,
}

fn group_runs<F: Fn(&Line) -> Option<String>>(lines: &[Line], field: F) -> Vec<Run> {
    let mut runs: Vec<Run> = Vec::new();
    let mut current: Option<usize> = None;
    for (index, line) in lines.iter().enumerate() {
        let key = match field(line) {
            Some(value) if !value.is_empty() => value,
            _ => {
                current = None;
                continue;
            }
        };
        let continue_run = match current {
            Some(at) => runs[at].key == key,
            None => false,
        };
        if !continue_run {
            runs.push(Run {
                key,
                start: index,
                ids: Vec::new(),
                end: index,
            });
            current = Some(runs.len() - 1);
        }
        if let Some(at) = current {
            runs[at].ids.push(line.id.clone());
            runs[at].end = index;
        }
    }
    runs
}

pub fn paragraph_runs(lines: &[Line]) -> Vec<Run> {
    group_runs(lines, |line| line.para_id.clone())
}

pub fn keep_runs(lines: &[Line]) -> Vec<Run> {
    group_runs(lines, |line| line.keep_group.clone())
}

pub fn sum_heights(entries: &[Entry]) -> f64 {
    entries.iter().map(|entry| entry.metrics.height).sum()
}

pub fn capacity(geometry: Option<&Geometry>) -> f64 {
    match geometry {
        Some(geo) => geo.cols.iter().map(|col| (col.bottom - col.top).max(0.0)).sum(),
        None => 0.0,
    }
}

pub fn used(page: Option<&Page>) -> f64 {
    match page {
        Some(value) => sum_heights(&value.lines),
        None => 0.0,
    }
}

pub fn fits(page: Option<&Page>, height: f64) -> bool {
    let used_value = used(page);
    let capacity_value = match page {
        Some(value) => capacity(Some(&value.geometry)),
        None => 0.0,
    };
    used_value + height <= capacity_value + 0.5
}

#[derive(Clone, Debug, PartialEq)]
pub struct BreakDecision {
    pub should_break: bool,
    pub rule: Option<String>,
    pub need: f64,
}

pub fn break_decision(
    entry: &Entry,
    next: Option<&Entry>,
    page: &Page,
    group_heights: &BTreeMap<String, f64>,
    settings: &KeepSettings,
) -> BreakDecision {
    let mut need = entry.metrics.height;
    let mut rule: Option<String> = None;
    if entry.keep_with_next {
        if let Some(next_entry) = next {
            need += next_entry.metrics.height;
            rule = Some("keep-with-next".to_string());
        }
    }
    if let Some(group) = &entry.keep_group {
        if let Some(height) = group_heights.get(group) {
            if *height > need {
                rule = Some("keep-lines-together".to_string());
            }
            if *height > need {
                need = *height;
            }
        }
    }
    if entry.table_row && !settings.table_split && rule.is_none() {
        rule = Some("table-row-split".to_string());
    }
    if !fits(Some(page), need) {
        let chosen = match rule {
            Some(value) => value,
            None => "page-overflow".to_string(),
        };
        return BreakDecision { should_break: true, rule: Some(chosen), need };
    }
    BreakDecision { should_break: false, rule: None, need }
}
