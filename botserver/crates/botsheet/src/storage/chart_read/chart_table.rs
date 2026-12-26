//! Tabular chart selection resolution: named series, labels and canonical
//! sheet-qualified references split out of `chart_ranges`.

use crate::types::Worksheet;

use super::chart_ranges::{
    parse_number, parse_number_text, resolve_areas, resolve_range_labels, ResolvedChartData,
    ResolvedChartSeries,
};

pub(crate) fn resolve_chart_data(
    range: &str,
    label_range: Option<&str>,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> ResolvedChartData {
    let Ok(areas) = resolve_areas(range, default_ws, worksheets) else {
        return ResolvedChartData::default();
    };
    let mut out = ResolvedChartData::default();
    for (ws_idx, r0, c0, r1, c1) in areas {
        let rect = resolve_rect(
            ws_idx,
            r0,
            c0,
            r1,
            c1,
            worksheets,
        );
        if out.labels.is_empty() && !rect.labels.is_empty() {
            out.labels = rect.labels;
        }
        out.series.extend(rect.series);
    }
    if let Some(label_ref) = label_range.map(str::trim).filter(|value| !value.is_empty()) {
        let labels = resolve_range_labels(label_ref, default_ws, worksheets);
        let canonical = canonical_range_ref(label_ref, default_ws, worksheets);
        if !labels.is_empty() {
            out.labels = labels.clone();
            for series in &mut out.series {
                series.categories = labels.clone();
                series.categories_ref = canonical.clone();
            }
        }
    } else {
        let shared_ref = out.series.iter().find_map(|series| series.categories_ref.clone());
        for series in &mut out.series {
            if series.categories.is_empty() && !out.labels.is_empty() {
                series.categories = out.labels.clone();
                if series.categories_ref.is_none() {
                    series.categories_ref = shared_ref.clone();
                }
            }
        }
    }
    if out.labels.is_empty() {
        if let Some(first) = out.series.first() {
            out.labels = first.categories.clone();
        }
    }
    out
}

/// Resolves and canonicalizes an explicit category label range so a label-only
/// edit keeps its source sheet binding.
pub(crate) fn resolve_chart_labels(
    range: &str,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Option<(Vec<String>, String)> {
    let trimmed = range.trim();
    if trimmed.is_empty() {
        return None;
    }
    let labels = resolve_range_labels(trimmed, default_ws, worksheets);
    let canonical = canonical_range_ref(trimmed, default_ws, worksheets)?;
    Some((labels, canonical))
}

struct RectResult {
    labels: Vec<String>,
    series: Vec<ResolvedChartSeries>,
}

fn resolve_rect(
    ws_idx: usize,
    r0: u32,
    c0: u32,
    r1: u32,
    c1: u32,
    worksheets: &[Worksheet],
) -> RectResult {
    let sheet_name = worksheets
        .get(ws_idx)
        .map(|ws| ws.name.as_str())
        .unwrap_or("");
    let first_col_labels = c1 > c0
        && (r0 + 1..=r1).any(|r| {
            let text = cell_text(worksheets, ws_idx, r, c0);
            !text.is_empty() && parse_number_text(&text).is_none()
        });
    let first_data_col = if first_col_labels { c0 + 1 } else { c0 };
    if first_data_col > c1 {
        return RectResult {
            labels: Vec::new(),
            series: Vec::new(),
        };
    }
    let header_row = r1 > r0
        && (first_data_col..=c1).any(|c| {
            let text = cell_text(worksheets, ws_idx, r0, c);
            !text.is_empty() && parse_number_text(&text).is_none()
        });
    let first_data_row = if header_row { r0 + 1 } else { r0 };
    let labels = if first_col_labels {
        (first_data_row..=r1)
            .map(|r| cell_text(worksheets, ws_idx, r, c0))
            .collect()
    } else {
        Vec::new()
    };
    let categories_ref = if first_col_labels && first_data_row <= r1 {
        Some(format_ref(sheet_name, first_data_row, c0, r1, c0))
    } else {
        None
    };
    let mut series = Vec::new();
    for c in first_data_col..=c1 {
        let mut values = Vec::new();
        for r in first_data_row..=r1 {
            let key = format!("{r},{c}");
            if let Some(cell) = worksheets
                .get(ws_idx)
                .and_then(|ws| ws.data.get(&key))
            {
                if let Some(num) = parse_number(cell) {
                    values.push(num);
                }
            }
        }
        if values.is_empty() {
            continue;
        }
        let header = if header_row {
            let text = cell_text(worksheets, ws_idx, r0, c);
            if text.is_empty() {
                None
            } else {
                Some(text)
            }
        } else {
            None
        };
        let name_ref = if header_row {
            Some(format_ref(sheet_name, r0, c, r0, c))
        } else {
            None
        };
        let values_ref = if first_data_row <= r1 {
            Some(format_ref(sheet_name, first_data_row, c, r1, c))
        } else {
            None
        };
        series.push(ResolvedChartSeries {
            name: header,
            values,
            categories: labels.clone(),
            name_ref,
            categories_ref: categories_ref.clone(),
            values_ref,
            dangling: false,
        });
    }
    RectResult { labels, series }
}

fn cell_text(worksheets: &[Worksheet], ws_idx: usize, row: u32, col: u32) -> String {
    let key = format!("{row},{col}");
    worksheets
        .get(ws_idx)
        .and_then(|ws| ws.data.get(&key))
        .and_then(|cell| cell.value.clone())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn canonical_range_ref(
    range: &str,
    default_ws: usize,
    worksheets: &[Worksheet],
) -> Option<String> {
    let areas = resolve_areas(range, default_ws, worksheets).ok()?;
    let parts: Vec<String> = areas
        .into_iter()
        .map(|(ws_idx, r0, c0, r1, c1)| {
            let name = worksheets
                .get(ws_idx)
                .map(|ws| ws.name.as_str())
                .unwrap_or("");
            format_ref(name, r0, c0, r1, c1)
        })
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(","))
    }
}

fn format_ref(sheet_name: &str, r0: u32, c0: u32, r1: u32, c1: u32) -> String {
    let start = format!("${}${}", col_name(c0), r0 + 1);
    let end = format!("${}${}", col_name(c1), r1 + 1);
    let cell_part = if r0 == r1 && c0 == c1 {
        start
    } else {
        format!("{start}:{end}")
    };
    format!("{}!{cell_part}", quote_sheet_name(sheet_name))
}

fn quote_sheet_name(name: &str) -> String {
    let mut chars = name.chars();
    let valid_start = matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_');
    let valid_rest = chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid_start && valid_rest {
        return name.to_string();
    }
    format!("'{}'", name.replace('\'', "''"))
}

fn col_name(col: u32) -> String {
    botsheet_core::formulas::refs::col_index_to_name(col).unwrap_or_else(|| "A".to_string())
}

