//! Chart model building (split from `chart_read` for the file-size ceiling).
//!
//! Turns a parsed chart part plus its drawing anchor into a
//! [`ChartDefinition`] — part location, anchor, type, title, legend, series and
//! categories, with every series reference resolved against the worksheet model
//! once, at import. [`config_from_definition`] then derives the UI projection
//! from the model alone, so a later read never opens the package again (#3193).

use crate::types::{
    ChartAnchor, ChartConfig, ChartDataset, ChartDefinition, ChartOptions, ChartPassthrough,
    ChartPosition, ChartSeries, Worksheet,
};

use super::chart_parse::ParsedChart;
use super::chart_ranges::{
    resolve_range_labels, resolve_single_cell, resolve_values_checked, RangeStatus,
};

const PALETTE: [&str; 8] = [
    "#3b82f6", "#ef4444", "#22c55e", "#eab308", "#a855f7", "#06b6d4", "#f97316", "#ec4899",
];

/// Where the chart part sits and how it is anchored on the sheet.
pub(crate) struct ChartLocation {
    pub(crate) chart_part: String,
    pub(crate) drawing_part: String,
    pub(crate) anchor: ChartAnchor,
    pub(crate) position: ChartPosition,
}

/// Builds the model definition for one parsed chart part.
pub(crate) fn build_definition(
    parsed: &ParsedChart,
    worksheet_index: usize,
    worksheets: &[Worksheet],
    location: &ChartLocation,
) -> ChartDefinition {
    let series = parsed
        .series
        .iter()
        .map(|series| {
            let (values, status) = if series.val_ref.is_empty() {
                let status = if series.literal_values.is_empty() {
                    RangeStatus::Empty
                } else {
                    RangeStatus::Ok
                };
                (series.literal_values.clone(), status)
            } else {
                resolve_values_checked(&series.val_ref, worksheet_index, worksheets)
            };
            let categories = if series.cat_ref.is_empty() {
                series.literal_categories.clone()
            } else {
                resolve_range_labels(&series.cat_ref, worksheet_index, worksheets)
            };
            let name = if !series.name.is_empty() {
                Some(series.name.clone())
            } else if !series.name_ref.is_empty() {
                resolve_single_cell(&series.name_ref, worksheet_index, worksheets)
            } else {
                None
            };
            ChartSeries {
                name,
                name_ref: non_empty(&series.name_ref),
                categories_ref: non_empty(&series.cat_ref),
                values_ref: non_empty(&series.val_ref),
                categories,
                values,
                // Only a real reference can dangle; literal points are complete
                // in the chart part itself.
                dangling: !series.val_ref.is_empty() && status.is_dangling(),
            }
        })
        .collect();

    ChartDefinition {
        part: location.chart_part.clone(),
        drawing_part: Some(location.drawing_part.clone()),
        anchor: Some(location.anchor),
        position: Some(location.position.clone()),
        raw_type: parsed.raw_type.clone(),
        chart_type: parsed.chart_type.clone(),
        title: parsed.title.clone(),
        legend_position: parsed.legend_pos.clone(),
        series,
        passthrough: ChartPassthrough {
            axes: parsed.has_axes,
            data_labels: parsed.has_data_labels,
            style: parsed.has_style,
        },
    }
}

/// Derives the UI projection from the definition; no package access.
pub(crate) fn config_from_definition(definition: &ChartDefinition) -> ChartConfig {
    let datasets = definition
        .series
        .iter()
        .enumerate()
        .map(|(index, series)| ChartDataset {
            label: series.name.clone().unwrap_or_default(),
            data: series.values.clone(),
            color: PALETTE[index % PALETTE.len()].to_string(),
            background_color: None,
        })
        .collect();
    let labels = definition
        .series
        .first()
        .map(|series| series.categories.clone())
        .unwrap_or_default();

    ChartConfig {
        id: uuid::Uuid::new_v4().to_string(),
        chart_type: definition.chart_type.clone(),
        title: definition.title.clone(),
        data_range: definition.data_range().unwrap_or_default().to_string(),
        label_range: definition.label_range().unwrap_or_default().to_string(),
        position: definition.position.clone().unwrap_or(ChartPosition {
            row: 0,
            col: 0,
            width: 300,
            height: 180,
        }),
        options: ChartOptions {
            show_legend: definition.legend_position.is_some(),
            show_grid: true,
            stacked: false,
            legend_position: definition.legend_position.clone(),
            x_axis_title: None,
            y_axis_title: None,
            extra: Default::default(),
        },
        datasets,
        labels,
        definition: Some(definition.clone()),
    }
}

fn non_empty(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}
