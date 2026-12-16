//! Chart series resolution for workbooks loaded from storage.
//!
//! The chart objects persisted next to a workbook keep the values that were
//! resolved when the package was imported. A package whose formulas had no
//! cached result therefore stored charts with empty `data`/`labels`, and the
//! grid drew 300x180 empty rooms (#2152). After the workbook is recalculated
//! the series are resolved again from the stored range references while their
//! names, source-sheet references and definition bindings are preserved (#4214).
use crate::types::{ChartConfig, ChartDataset, Worksheet};
/// Guards against a pathological `data_range` string.
const MAX_RANGE_TOKENS: usize = 64;
const DEFAULT_SERIES_COLOR: &str = "#3b82f6";
/// Splits a stored range spec into individual range tokens.
///
/// Accepts both comma-separated references (`'A'!$B$2:$B$5,'A'!$D$2:$D$5`) and
/// the legacy concatenated form (`'Monthly'!$B$5:$B$28'Monthly'!$E$5:$E$28`).
pub fn split_range_tokens(spec: &str) -> Vec<String> {
    let chars: Vec<char> = spec.trim().chars().collect();
    let mut tokens = Vec::new();
    let mut start = 0usize;
    let mut index = 0usize;
    let mut in_quotes = false;
    while index < chars.len() && tokens.len() < MAX_RANGE_TOKENS {
        let ch = chars[index];
        if ch == '\'' {
            if in_quotes && index + 1 < chars.len() && chars[index + 1] == '\'' {
                index += 2;
                continue;
            }
            if !in_quotes && index > start {
                let previous: String = chars[start..index].iter().collect();
                let trimmed = previous.trim();
                if !trimmed.is_empty() && !trimmed.ends_with('!') && trimmed.contains(':') {
                    tokens.push(trimmed.to_string());
                    start = index;
                }
            }
            in_quotes = !in_quotes;
        } else if ch == ',' && !in_quotes {
            let token: String = chars[start..index].iter().collect();
            if !token.trim().is_empty() {
                tokens.push(token.trim().to_string());
            }
            start = index + 1;
        }
        index += 1;
    }
    if start < chars.len() {
        let token: String = chars[start..].iter().collect();
        if !token.trim().is_empty() {
            tokens.push(token.trim().to_string());
        }
    }
    tokens
}
/// `'Monthly'!$B$5:$B$28` → (`Monthly`, 4, 1, 27, 1); indices are 0-based.
pub fn parse_range_token(token: &str) -> Option<(String, u32, u32, u32, u32)> {
    let trimmed = token.trim();
    let (sheet, rest) = if let Some(after_quote) = trimmed.strip_prefix('\'') {
        let chars: Vec<char> = after_quote.chars().collect();
        let mut name = String::new();
        let mut i = 0usize;
        let mut closed = None;
        while i < chars.len() {
            if chars[i] == '\'' {
                if i + 1 < chars.len() && chars[i + 1] == '\'' {
                    name.push('\'');
                    i += 2;
                    continue;
                }
                closed = Some(i);
                break;
            }
            name.push(chars[i]);
            i += 1;
        }
        let close = closed?;
        let tail: String = chars[close + 1..].iter().collect();
        let rest = tail.trim_start().strip_prefix('!')?;
        (name, rest.to_string())
    } else {
        match trimmed.rsplit_once('!') {
            Some((sheet, rest)) => (sheet.trim().to_string(), rest.to_string()),
            None => (String::new(), trimmed.to_string()),
        }
    };
    let cleaned = rest.replace('$', "");
    let (first, last) = match cleaned.split_once(':') {
        Some((first, last)) => (first.to_string(), last.to_string()),
        None => (cleaned.clone(), cleaned),
    };
    let (c0, r0) = parse_cell(&first)?;
    let (c1, r1) = parse_cell(&last)?;
    Some((sheet, r0, c0, r1, c1))
}
fn parse_cell(text: &str) -> Option<(u32, u32)> {
    let letters: String = text
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let digits: String = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if letters.is_empty() || digits.is_empty() {
        return None;
    }
    let mut column = 0u32;
    for ch in letters.to_ascii_uppercase().chars() {
        column = column * 26 + (ch as u32 - 64);
    }
    let row: u32 = digits.parse().ok()?;
    if column == 0 || row == 0 {
        return None;
    }
    Some((column - 1, row - 1))
}
fn sheet_index(worksheets: &[Worksheet], sheet: &str, fallback: usize) -> Option<usize> {
    if sheet.is_empty() {
        return Some(fallback);
    }
    // A named sheet that no longer exists must not silently read the chart's
    // owning sheet: that rendered the wrong workbook values as chart data.
    worksheets
        .iter()
        .position(|ws| ws.name.eq_ignore_ascii_case(sheet))
}
fn resolve_numbers(
    worksheets: &[Worksheet],
    sheet: &str,
    (r0, c0, r1, c1): (u32, u32, u32, u32),
    fallback: usize,
) -> Vec<f64> {
    let Some(index) = sheet_index(worksheets, sheet, fallback) else {
        return Vec::new();
    };
    let Some(worksheet) = worksheets.get(index) else {
        return Vec::new();
    };
    let mut values = Vec::new();
    for row in r0..=r1 {
        for col in c0..=c1 {
            let key = format!("{row},{col}");
            let Some(cell) = worksheet.data.get(&key) else {
                continue;
            };
            let number = cell
                .typed
                .as_ref()
                .and_then(|typed| typed.as_number())
                .or_else(|| {
                    cell.value
                        .as_deref()
                        .and_then(|value| value.trim().parse::<f64>().ok())
                });
            if let Some(number) = number {
                values.push(number);
            }
        }
    }
    values
}
fn resolve_labels(
    worksheets: &[Worksheet],
    sheet: &str,
    (r0, c0, r1, c1): (u32, u32, u32, u32),
    fallback: usize,
) -> Vec<String> {
    let Some(index) = sheet_index(worksheets, sheet, fallback) else {
        return Vec::new();
    };
    let Some(worksheet) = worksheets.get(index) else {
        return Vec::new();
    };
    let mut labels = Vec::new();
    for row in r0..=r1 {
        for col in c0..=c1 {
            let key = format!("{row},{col}");
            if let Some(cell) = worksheet.data.get(&key) {
                labels.push(cell.value.clone().unwrap_or_default());
            }
        }
    }
    labels
}
fn resolve_numbers_spec(worksheets: &[Worksheet], spec: &str, fallback: usize) -> Vec<f64> {
    split_range_tokens(spec)
        .iter()
        .filter_map(|token| parse_range_token(token))
        .flat_map(|(sheet, r0, c0, r1, c1)| {
            resolve_numbers(worksheets, &sheet, (r0, c0, r1, c1), fallback)
        })
        .collect()
}
fn resolve_labels_spec(worksheets: &[Worksheet], spec: &str, fallback: usize) -> Vec<String> {
    let mut labels = Vec::new();
    for token in split_range_tokens(spec) {
        let Some((sheet, r0, c0, r1, c1)) = parse_range_token(&token) else {
            continue;
        };
        labels.extend(resolve_labels(
            worksheets,
            &sheet,
            (r0, c0, r1, c1),
            fallback,
        ));
    }
    labels
}
/// Series resolved in a first pass, while the workbook is still only read.
struct ResolvedChart {
    series: Vec<Vec<f64>>,
    labels: Vec<String>,
}
struct ResolvedSeriesRefresh {
    values: Vec<f64>,
    categories: Vec<String>,
    dangling: bool,
}
enum RefreshPlan {
    Defined(Vec<ResolvedSeriesRefresh>),
    Legacy(ResolvedChart),
}
fn resolve_legacy_chart(
    worksheets: &[Worksheet],
    chart: &ChartConfig,
    fallback: usize,
) -> ResolvedChart {
    let series: Vec<Vec<f64>> = split_range_tokens(&chart.data_range)
        .iter()
        .filter_map(|token| parse_range_token(token))
        .map(|(sheet, r0, c0, r1, c1)| {
            resolve_numbers(worksheets, &sheet, (r0, c0, r1, c1), fallback)
        })
        .collect();
    let labels = split_range_tokens(&chart.label_range)
        .first()
        .and_then(|token| parse_range_token(token))
        .map(|(sheet, r0, c0, r1, c1)| {
            resolve_labels(worksheets, &sheet, (r0, c0, r1, c1), fallback)
        })
        .unwrap_or_default();
    ResolvedChart { series, labels }
}
fn resolve_definition_chart(
    worksheets: &[Worksheet],
    chart: &ChartConfig,
    fallback: usize,
) -> Option<Vec<ResolvedSeriesRefresh>> {
    let definition = chart.definition.as_ref()?;
    if definition.series.is_empty() {
        return None;
    }
    Some(
        definition
            .series
            .iter()
            .map(|series| {
                let values_ref = series
                    .values_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty());
                let values = match values_ref {
                    Some(reference) => resolve_numbers_spec(worksheets, reference, fallback),
                    None => series.values.clone(),
                };
                let dangling = values_ref.is_some() && values.is_empty();
                let categories = match series
                    .categories_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                {
                    Some(reference) => resolve_labels_spec(worksheets, reference, fallback),
                    None => series.categories.clone(),
                };
                ResolvedSeriesRefresh {
                    values,
                    categories,
                    dangling,
                }
            })
            .collect(),
    )
}
fn plan_for_chart(
    worksheets: &[Worksheet],
    chart: &ChartConfig,
    fallback: usize,
) -> Option<RefreshPlan> {
    if chart.definition.is_some() {
        return resolve_definition_chart(worksheets, chart, fallback).map(RefreshPlan::Defined);
    }
    let has_data = chart.datasets.iter().any(|set| !set.data.is_empty());
    if has_data {
        return None;
    }
    let resolved = resolve_legacy_chart(worksheets, chart, fallback);
    if resolved.series.iter().all(|set| set.is_empty()) {
        None
    } else {
        Some(RefreshPlan::Legacy(resolved))
    }
}
/// Refills chart series and labels from their stored references. Returns the
/// number of charts updated. Workbook-backed definitions refresh their resolved
/// values while keeping names, source references, part/anchor bindings and
/// dataset colours; legacy charts without data are filled from their ranges.
pub fn refresh_chart_data(worksheets: &mut [Worksheet]) -> usize {
    let plans: Vec<Vec<Option<RefreshPlan>>> = worksheets
        .iter()
        .enumerate()
        .map(|(index, worksheet)| match worksheet.charts.as_ref() {
            Some(charts) => charts
                .iter()
                .map(|chart| plan_for_chart(worksheets, chart, index))
                .collect(),
            None => Vec::new(),
        })
        .collect();
    let mut updated = 0;
    for (index, charts) in worksheets.iter_mut().enumerate() {
        let Some(charts) = charts.charts.as_mut() else {
            continue;
        };
        for (chart_index, chart) in charts.iter_mut().enumerate() {
            let Some(plan) = plans
                .get(index)
                .and_then(|plans| plans.get(chart_index))
                .and_then(|plan| plan.as_ref())
            else {
                continue;
            };
            let changed = match plan {
                RefreshPlan::Defined(resolved) => apply_defined_refresh(chart, resolved),
                RefreshPlan::Legacy(resolved) => apply_legacy_refresh(chart, resolved),
            };
            if changed {
                updated += 1;
            }
        }
    }
    updated
}
fn apply_defined_refresh(chart: &mut ChartConfig, resolved: &[ResolvedSeriesRefresh]) -> bool {
    let mut changed = false;
    if let Some(definition) = chart.definition.as_mut() {
        for (series, update) in definition.series.iter_mut().zip(resolved.iter()) {
            if series.values != update.values {
                series.values = update.values.clone();
                changed = true;
            }
            if series.categories != update.categories {
                series.categories = update.categories.clone();
                changed = true;
            }
            if series.dangling != update.dangling {
                series.dangling = update.dangling;
                changed = true;
            }
        }
    }
    let names: Vec<Option<String>> = chart
        .definition
        .as_ref()
        .map(|definition| {
            definition
                .series
                .iter()
                .map(|series| series.name.clone())
                .collect()
        })
        .unwrap_or_default();
    while chart.datasets.len() < resolved.len() {
        let index = chart.datasets.len();
        chart.datasets.push(ChartDataset {
            label: names
                .get(index)
                .cloned()
                .flatten()
                .unwrap_or_default(),
            data: Vec::new(),
            color: DEFAULT_SERIES_COLOR.to_string(),
            background_color: None,
        });
        changed = true;
    }
    for (series_index, update) in resolved.iter().enumerate() {
        if let Some(dataset) = chart.datasets.get_mut(series_index) {
            if dataset.data != update.values {
                dataset.data = update.values.clone();
                changed = true;
            }
            if dataset.label.trim().is_empty() {
                if let Some(name) = names
                    .get(series_index)
                    .cloned()
                    .flatten()
                    .filter(|name| !name.trim().is_empty())
                {
                    dataset.label = name;
                    changed = true;
                }
            }
        }
    }
    if let Some(labels) = resolved
        .iter()
        .find_map(|series| (series.categories.len() >= series.values.len() && !series.categories.is_empty()).then(|| series.categories.clone()))
    {
        if chart.labels != labels {
            chart.labels = labels;
            changed = true;
        }
    }
    changed
}
fn apply_legacy_refresh(chart: &mut ChartConfig, resolved: &ResolvedChart) -> bool {
    if chart.datasets.is_empty() {
        chart.datasets = resolved
            .series
            .iter()
            .map(|data| ChartDataset {
                label: String::new(),
                data: data.clone(),
                color: DEFAULT_SERIES_COLOR.to_string(),
                background_color: None,
            })
            .collect();
    } else {
        for (series_index, data) in resolved.series.iter().enumerate() {
            if let Some(dataset) = chart.datasets.get_mut(series_index) {
                if dataset.data.is_empty() {
                    dataset.data = data.clone();
                }
            }
        }
    }
    if chart.labels.is_empty() && !resolved.labels.is_empty() {
        chart.labels = resolved.labels.clone();
    }
    true
}
#[cfg(test)]
#[path = "chart_data_tests.rs"]
mod tests;
