//! Pure chart model helpers for the create/update handlers.
//!
//! Keeps series naming, dataset projection and definition metadata preservation
//! out of the async handlers so a title-only edit never rebuilds series or
//! loses the imported part/anchor bindings (#4214).

use crate::storage::chart_read::{
    resolve_chart_data, resolve_chart_labels, ResolvedChartData, ResolvedChartSeries,
};
use crate::types::{
    ChartAnchor, ChartDataset, ChartDefinition, ChartOptions, ChartPosition, ChartSeries,
    Worksheet,
};

const PALETTE: [&str; 8] = [
    "#3b82f6", "#ef4444", "#22c55e", "#eab308", "#a855f7", "#06b6d4", "#f97316", "#ec4899",
];

pub(super) fn default_color(index: usize) -> String {
    PALETTE[index % PALETTE.len()].to_string()
}

/// Projects resolved series into UI datasets, preserving the previous colour
/// and fallback name at the same index when the source header is absent.
pub(super) fn datasets_from_resolved(
    data: &ResolvedChartData,
    previous: &[ChartDataset],
) -> Vec<ChartDataset> {
    data.series
        .iter()
        .enumerate()
        .filter(|(_, series)| !series.values.is_empty())
        .map(|(index, series)| {
            let inherited = previous.get(index);
            let label = series
                .name
                .clone()
                .filter(|name| !name.trim().is_empty())
                .or_else(|| {
                    inherited
                        .map(|dataset| dataset.label.clone())
                        .filter(|label| !label.trim().is_empty())
                })
                .unwrap_or_else(|| format!("Series {}", index + 1));
            ChartDataset {
                label,
                data: series.values.clone(),
                color: inherited
                    .map(|dataset| dataset.color.clone())
                    .filter(|color| !color.trim().is_empty())
                    .unwrap_or_else(|| default_color(index)),
                background_color: inherited.and_then(|dataset| dataset.background_color.clone()),
            }
        })
        .collect()
}

/// Resolves a picker `series_config` array into named series in the chosen
/// order, honouring per-series value ranges and the chart-level category range.
pub(super) fn resolved_from_series_config(
    raw: &serde_json::Value,
    fallback: &ResolvedChartData,
    label_range: Option<&str>,
    worksheet_index: usize,
    worksheets: &[Worksheet],
) -> Option<ResolvedChartData> {
    let items = raw.as_array()?;
    if items.is_empty() {
        return None;
    }
    let explicit_labels = label_range
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .and_then(|range| resolve_chart_labels(range, worksheet_index, worksheets));
    let fallback_categories = fallback
        .series
        .iter()
        .find(|series| !series.categories.is_empty())
        .map(|series| (series.categories.clone(), series.categories_ref.clone()));
    let mut series = Vec::new();
    for item in items {
        let Some(values) = item
            .get("values")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        let resolved = resolve_chart_data(values, None, worksheet_index, worksheets);
        let Some(first) = resolved.series.into_iter().next() else {
            continue;
        };
        let label = item
            .get("label")
            .and_then(serde_json::Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty());
        let name = label.map(str::to_string).or_else(|| first.name.clone());
        let matched = fallback
            .series
            .iter()
            .find(|series| series.values_ref == first.values_ref);
        let fallback_name_ref = matched.and_then(|series| series.name_ref.clone());
        let name_ref = if label.is_some() && label != first.name.as_deref() {
            if matched.is_some_and(|series| series.name.as_deref() == label) {
                fallback_name_ref
            } else {
                None
            }
        } else {
            first.name_ref.clone().or(fallback_name_ref)
        };
        let (categories, categories_ref) = match &explicit_labels {
            Some((labels, reference)) => (labels.clone(), Some(reference.clone())),
            None if !first.categories.is_empty() => {
                (first.categories.clone(), first.categories_ref.clone())
            }
            None => fallback_categories.clone().unwrap_or_default(),
        };
        series.push(ResolvedChartSeries {
            name,
            name_ref,
            categories_ref,
            values_ref: first.values_ref,
            categories,
            values: first.values,
            dangling: first.dangling,
        });
    }
    if series.is_empty() {
        return None;
    }
    let labels = explicit_labels
        .map(|(labels, _)| labels)
        .or_else(|| {
            series
                .iter()
                .find(|item| !item.categories.is_empty())
                .map(|item| item.categories.clone())
        })
        .unwrap_or_else(|| fallback.labels.clone());
    Some(ResolvedChartData { labels, series })
}

pub(super) fn raw_type_for(chart_type: &str) -> &'static str {
    match chart_type.trim().to_ascii_lowercase().as_str() {
        "line" | "line_chart" => "lineChart",
        "area" | "area_chart" => "areaChart",
        "scatter" | "scatter_chart" => "scatterChart",
        "radar" | "radar_chart" => "radarChart",
        "pie" | "pie_chart" => "pieChart",
        "donut" | "doughnut" | "donut_chart" | "doughnut_chart" => "doughnutChart",
        "column" => "colChart",
        _ => "barChart",
    }
}

/// Maps persisted chart option flags to the OOXML legend position; hidden
/// legends stay absent so export/reimport preserve `show_legend: false`.
pub(super) fn legend_position_for_options(options: &ChartOptions) -> Option<String> {
    if !options.show_legend {
        return None;
    }
    let raw = options
        .extra
        .get("legend")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_ascii_lowercase)
        .or_else(|| {
            options
                .legend_position
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_ascii_lowercase)
        });
    match raw.as_deref() {
        Some("none") | Some("hidden") => None,
        Some("top") | Some("t") => Some("t".to_string()),
        Some("bottom") | Some("b") => Some("b".to_string()),
        Some("left") | Some("l") => Some("l".to_string()),
        Some("right") | Some("r") | Some("auto") => Some("r".to_string()),
        Some(_) => Some("r".to_string()),
        None => Some("r".to_string()),
    }
}

/// Builds the workbook-backed chart definition for a newly created chart so
/// named series, source-sheet references and Excel bindings survive later
/// edits, refreshes and export (#4214).
pub(super) fn definition_from_resolved(
    chart_type: &str,
    title: &str,
    position: &ChartPosition,
    resolved: &ResolvedChartData,
    options: &ChartOptions,
    part_index: usize,
) -> ChartDefinition {
    let to_col = position.col + (position.width / 64).max(4);
    let to_row = position.row + (position.height / 20).max(8);
    ChartDefinition {
        part: format!("xl/charts/chart{}.xml", part_index.max(1)),
        drawing_part: None,
        anchor: Some(ChartAnchor {
            from_row: position.row,
            from_col: position.col,
            to_row: Some(to_row),
            to_col: Some(to_col),
        }),
        position: Some(position.clone()),
        raw_type: raw_type_for(chart_type).to_string(),
        chart_type: chart_type.to_string(),
        title: title.to_string(),
        legend_position: legend_position_for_options(options),
        series: resolved
            .series
            .iter()
            .map(series_from_resolved)
            .collect(),
        passthrough: Default::default(),
    }
}

/// Updates identity fields and, only when a range was actually re-resolved,
/// the series references. Part, drawing part, anchor and passthrough features
/// are always kept intact.
pub(super) fn apply_definition_edit(
    definition: &mut ChartDefinition,
    chart_type: Option<&str>,
    title: Option<&str>,
    resolved: Option<&ResolvedChartData>,
) {
    if let Some(chart_type) = chart_type {
        definition.chart_type = chart_type.to_string();
        definition.raw_type = raw_type_for(chart_type).to_string();
    }
    if let Some(title) = title {
        definition.title = title.to_string();
    }
    let Some(resolved) = resolved else { return };
    if resolved.series.is_empty() {
        return;
    }
    definition.series = resolved
        .series
        .iter()
        .map(series_from_resolved)
        .collect();
}

fn series_from_resolved(series: &ResolvedChartSeries) -> ChartSeries {
    ChartSeries {
        name: series.name.clone(),
        name_ref: series.name_ref.clone(),
        categories_ref: series.categories_ref.clone(),
        values_ref: series.values_ref.clone(),
        categories: series.categories.clone(),
        values: series.values.clone(),
        dangling: series.dangling,
    }
}

/// Keeps the stored Excel anchor/position in sync when a chart is dragged or
/// resized in the UI.
pub(super) fn apply_definition_position(
    definition: &mut ChartDefinition,
    position: &ChartPosition,
) {
    definition.position = Some(position.clone());
    let to_col = position.col + (position.width / 64).max(4);
    let to_row = position.row + (position.height / 20).max(8);
    definition.anchor = Some(ChartAnchor {
        from_row: position.row,
        from_col: position.col,
        to_row: Some(to_row),
        to_col: Some(to_col),
    });
}

/// Resolves a label-range-only edit to labels plus the canonical source ref.
pub(super) fn resolve_label_update(
    range: Option<&str>,
    worksheet_index: usize,
    worksheets: &[Worksheet],
) -> Option<(Vec<String>, Option<String>)> {
    let range = range?;
    let trimmed = range.trim();
    if trimmed.is_empty() {
        return Some((Vec::new(), None));
    }
    Some(
        resolve_chart_labels(trimmed, worksheet_index, worksheets)
            .map(|(labels, reference)| (labels, Some(reference)))
            .unwrap_or_else(|| (Vec::new(), Some(trimmed.to_string()))),
    )
}

/// Applies a category-range-only edit without rebuilding the named series or
/// changing their value/source-sheet references.
pub(super) fn apply_label_update(
    chart: &mut crate::types::ChartConfig,
    labels: &[String],
    categories_ref: Option<&str>,
) {
    chart.labels = labels.to_vec();
    chart.label_range = categories_ref.unwrap_or_default().to_string();
    if let Some(definition) = chart.definition.as_mut() {
        for series in &mut definition.series {
            series.categories = labels.to_vec();
            series.categories_ref = categories_ref.map(str::to_string);
        }
    }
}

#[cfg(test)]
#[path = "charts_model_tests.rs"]
mod tests;
