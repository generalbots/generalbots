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

use super::ParsedChart;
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
pub(crate) fn config_from_definition(
    definition: &ChartDefinition,
    parsed: &ParsedChart,
) -> ChartConfig {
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
        options: options_from_parsed(definition, parsed),
        datasets,
        labels,
        definition: Some(definition.clone()),
    }
}

fn options_from_parsed(definition: &ChartDefinition, parsed: &ParsedChart) -> ChartOptions {
    let mut extra = std::collections::BTreeMap::new();
    if let Some(position) = parsed.legend_pos.as_deref() {
        let name = match position.to_ascii_lowercase().as_str() {
            "r" | "right" => "right",
            "l" | "left" => "left",
            "t" | "top" => "top",
            "b" | "bottom" => "bottom",
            _ => "right",
        };
        extra.insert("legend".to_string(), serde_json::json!(name));
    }
    if parsed.data_labels_show {
        extra.insert("dataLabels".to_string(), serde_json::json!(true));
    }
    if let Some(title) = parsed.x_title.as_deref().filter(|value| !value.trim().is_empty()) {
        extra.insert("xTitle".to_string(), serde_json::json!(title.trim()));
    }
    if let Some(title) = parsed.y_title.as_deref().filter(|value| !value.trim().is_empty()) {
        extra.insert("yTitle".to_string(), serde_json::json!(title.trim()));
    }
    if let Some(unit) = parsed.axis_unit.as_deref().filter(|value| !value.trim().is_empty()) {
        extra.insert("axisUnit".to_string(), serde_json::json!(unit.trim()));
    }
    if let Some(format) = parsed.axis_format.as_deref()
        .filter(|value| !value.trim().is_empty() && !value.eq_ignore_ascii_case("General"))
    {
        extra.insert("numberFormat".to_string(), serde_json::json!(format.trim()));
    }
    if let Some(blanks) = parsed.disp_blanks.as_deref() {
        let missing = match blanks {
            "zero" => "zero",
            "span" => "connect",
            _ => "gap",
        };
        extra.insert("missing".to_string(), serde_json::json!(missing));
    }
    if let Some(min) = parsed.axis_min.filter(|value| value.is_finite()) {
        extra.insert("min".to_string(), serde_json::json!(min.to_string()));
    }
    if let Some(max) = parsed.axis_max.filter(|value| value.is_finite()) {
        extra.insert("max".to_string(), serde_json::json!(max.to_string()));
    }
    if !parsed.series.is_empty() {
        let base_type = parsed.series.first()
            .map(|series| series.series_type.as_str())
            .unwrap_or("auto");
        let configs: Vec<serde_json::Value> = parsed.series.iter().enumerate().map(|(index, item)| {
            let bound = definition.series.get(index);
            let label = bound.and_then(|series| series.name.clone())
                .or_else(|| (!item.name.is_empty()).then_some(item.name.clone()))
                .unwrap_or_default();
            let values = bound.and_then(|series| series.values_ref.clone())
                .or_else(|| (!item.val_ref.is_empty()).then_some(item.val_ref.clone()))
                .unwrap_or_default();
            let axis = if item.secondary_axis { "secondary" } else { "primary" };
            let kind = if axis == "primary" && item.series_type.as_str() == base_type {
                "auto"
            } else {
                item.series_type.as_str()
            };
            serde_json::json!({
                "label": label,
                "values": values,
                "color": item.color.clone().unwrap_or_default(),
                "type": kind,
                "axis": axis,
                "format": item.format.clone().unwrap_or_default(),
            })
        }).collect();
        extra.insert("seriesConfig".to_string(), serde_json::Value::Array(configs));
    }
    ChartOptions {
        show_legend: parsed.legend_pos.is_some(),
        show_grid: parsed.show_grid || parsed.has_axes,
        stacked: matches!(
            parsed.grouping.as_deref(),
            Some("stacked") | Some("percentStacked")
        ),
        legend_position: parsed.legend_pos.clone(),
        x_axis_title: parsed.x_title.clone(),
        y_axis_title: parsed.y_title.clone(),
        extra,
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
