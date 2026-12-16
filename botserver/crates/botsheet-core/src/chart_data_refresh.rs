//! Chart data refresh split from `chart_data` so both files stay inside the
//! project size ceiling.

use crate::types::{ChartConfig, ChartDataset, Worksheet};

use super::{parse_range_token, split_range_tokens};

const DEFAULT_SERIES_COLOR: &str = "#3b82f6";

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
    name: Option<String>,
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
fn resolve_name_spec(
    worksheets: &[Worksheet],
    spec: &str,
    fallback: usize,
) -> Option<String> {
    split_range_tokens(spec).into_iter().find_map(|token| {
        let (sheet, r0, c0, _, _) = parse_range_token(&token)?;
        let index = sheet_index(worksheets, &sheet, fallback)?;
        let worksheet = worksheets.get(index)?;
        let cell = worksheet.data.get(&format!("{r0},{c0}"))?;
        let value = cell.value.as_deref()?.trim();
        if value.is_empty() {
            None
        } else {
            Some(value.to_string())
        }
    })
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
                let name = series
                    .name_ref
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .and_then(|reference| resolve_name_spec(worksheets, reference, fallback));
                ResolvedSeriesRefresh {
                    name,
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
            if let Some(name) = update.name.as_deref().filter(|name| !name.trim().is_empty()) {
                if series.name.as_deref() != Some(name) {
                    series.name = Some(name.to_string());
                    changed = true;
                }
            }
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
    if chart.datasets.len() > resolved.len() {
        chart.datasets.truncate(resolved.len());
        changed = true;
    }
    while chart.datasets.len() < resolved.len() {
        let index = chart.datasets.len();
        chart.datasets.push(ChartDataset {
            label: names.get(index).cloned().flatten().unwrap_or_default(),
            data: Vec::new(),
            color: DEFAULT_SERIES_COLOR.to_string(),
            background_color: None,
        });
        changed = true;
    }
    for (series_index, update) in resolved.iter().enumerate() {
        let resolved_name = update
            .name
            .clone()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| {
                names
                    .get(series_index)
                    .cloned()
                    .flatten()
                    .filter(|name| !name.trim().is_empty())
            });
        if let Some(dataset) = chart.datasets.get_mut(series_index) {
            if dataset.data != update.values {
                dataset.data = update.values.clone();
                changed = true;
            }
            if let Some(name) = resolved_name {
                if dataset.label != name {
                    dataset.label = name;
                    changed = true;
                }
            }
        }
    }
    let labels = resolved
        .iter()
        .find_map(|series| {
            (series.categories.len() >= series.values.len() && !series.categories.is_empty())
                .then(|| series.categories.clone())
        })
        .or_else(|| resolved.first().map(|series| series.categories.clone()))
        .unwrap_or_default();
    if chart.labels != labels {
        chart.labels = labels;
        changed = true;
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
