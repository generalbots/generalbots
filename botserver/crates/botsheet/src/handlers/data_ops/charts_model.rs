//! Pure chart model helpers for the create/update handlers.
//!
//! Keeps series naming, dataset projection and definition metadata preservation
//! out of the async handlers so a title-only edit never rebuilds series or
//! loses the imported part/anchor bindings (#4214).

use crate::storage::chart_read::{ResolvedChartData, ResolvedChartSeries};
use crate::types::{ChartAnchor, ChartDataset, ChartDefinition, ChartPosition, ChartSeries};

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

/// Builds the workbook-backed chart definition for a newly created chart so
/// named series, source-sheet references and Excel bindings survive later
/// edits, refreshes and export (#4214).
pub(super) fn definition_from_resolved(
    chart_type: &str,
    title: &str,
    position: &ChartPosition,
    resolved: &ResolvedChartData,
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
        legend_position: Some("r".to_string()),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn resolving_series() -> ResolvedChartData {
        ResolvedChartData {
            labels: vec!["Jan".to_string(), "Feb".to_string()],
            series: vec![
                ResolvedChartSeries {
                    name: Some("Sales".to_string()),
                    values: vec![-40.0, 80.0],
                    categories: vec!["Jan".to_string(), "Feb".to_string()],
                    name_ref: Some("Plan1!$B$1".to_string()),
                    categories_ref: Some("Plan1!$A$2:$A$3".to_string()),
                    values_ref: Some("Plan1!$B$2:$B$3".to_string()),
                    dangling: false,
                },
                ResolvedChartSeries {
                    name: Some("Cost".to_string()),
                    values: vec![5.0, 12.0],
                    categories: vec!["Jan".to_string(), "Feb".to_string()],
                    name_ref: Some("Plan1!$C$1".to_string()),
                    categories_ref: Some("Plan1!$A$2:$A$3".to_string()),
                    values_ref: Some("Plan1!$C$2:$C$3".to_string()),
                    dangling: false,
                },
            ],
        }
    }

    fn definition() -> ChartDefinition {
        ChartDefinition {
            part: "xl/charts/chart1.xml".to_string(),
            drawing_part: Some("xl/drawings/drawing1.xml".to_string()),
            anchor: Some(ChartAnchor {
                from_row: 5,
                from_col: 1,
                to_row: Some(13),
                to_col: Some(7),
            }),
            position: Some(ChartPosition {
                row: 5,
                col: 1,
                width: 400,
                height: 300,
            }),
            raw_type: "barChart".to_string(),
            chart_type: "bar".to_string(),
            title: "Old".to_string(),
            legend_position: Some("r".to_string()),
            series: Vec::new(),
            passthrough: Default::default(),
        }
    }

    #[test]
    fn title_only_edit_keeps_series_and_bindings() {
        let mut def = definition();
        def.series = resolving_series().series.iter().map(series_from_resolved).collect();
        let before_series = def.series.clone();
        let before_part = def.part.clone();
        let before_anchor = def.anchor;
        apply_definition_edit(&mut def, None, Some("New title"), None);
        assert_eq!(def.title, "New title");
        assert_eq!(def.series, before_series);
        assert_eq!(def.part, before_part);
        assert_eq!(def.anchor, before_anchor);
    }

    #[test]
    fn resolved_edit_updates_named_series_refs_and_preserves_colours() {
        let data = resolving_series();
        let previous = vec![
            ChartDataset {
                label: "Old Sales".to_string(),
                data: vec![1.0],
                color: "#111111".to_string(),
                background_color: None,
            },
            ChartDataset {
                label: "Old Cost".to_string(),
                data: vec![2.0],
                color: "#222222".to_string(),
                background_color: None,
            },
        ];
        let datasets = datasets_from_resolved(&data, &previous);
        assert_eq!(datasets.len(), 2);
        assert_eq!(datasets[0].label, "Sales");
        assert_eq!(datasets[0].color, "#111111");
        assert_eq!(datasets[1].label, "Cost");
        assert_eq!(datasets[1].color, "#222222");

        let mut def = definition();
        apply_definition_edit(&mut def, None, None, Some(&data));
        assert_eq!(def.series.len(), 2);
        assert_eq!(def.series[0].name.as_deref(), Some("Sales"));
        assert_eq!(
            def.series[1].values_ref.as_deref(),
            Some("Plan1!$C$2:$C$3")
        );
        assert_eq!(def.part, "xl/charts/chart1.xml");
        assert_eq!(def.anchor.map(|anchor| anchor.from_row), Some(5));
    }

    #[test]
    fn moving_chart_updates_position_and_anchor_but_not_part() {
        let mut def = definition();
        apply_definition_position(
            &mut def,
            &ChartPosition {
                row: 6,
                col: 0,
                width: 320,
                height: 200,
            },
        );
        let anchor = def.anchor.expect("anchor");
        assert_eq!(anchor.from_row, 6);
        assert_eq!(anchor.from_col, 0);
        assert_eq!(def.position.map(|position| position.col), Some(0));
        assert_eq!(def.part, "xl/charts/chart1.xml");
    }

    #[test]
    fn chart_options_keep_advanced_picker_fields_across_round_trip() {
        use crate::types::ChartOptions;
        let parsed: ChartOptions = serde_json::from_value(serde_json::json!({
            "show_legend": true,
            "palette": "contrast",
            "legend": "top",
            "analysis": { "trendline": "linear" },
            "seriesConfig": [{ "label": "Sales", "values": "Sheet1!$B$2:$B$3" }]
        }))
        .expect("advanced chart options deserialize");
        assert!(parsed.show_legend);
        assert_eq!(
            parsed.extra.get("palette").and_then(|value| value.as_str()),
            Some("contrast")
        );
        assert_eq!(
            parsed.extra.get("analysis").and_then(|value| value.get("trendline")).and_then(|value| value.as_str()),
            Some("linear")
        );
        let encoded = serde_json::to_value(&parsed).expect("serialize options");
        assert_eq!(encoded["legend"], serde_json::json!("top"));
        assert_eq!(encoded["seriesConfig"][0]["label"], serde_json::json!("Sales"));
    }

    #[test]
    fn type_edit_keeps_native_ooxml_raw_type_and_bindings() {
        let mut def = definition();
        apply_definition_edit(&mut def, Some("scatter"), None, None);
        assert_eq!(def.chart_type, "scatter");
        assert_eq!(def.raw_type, "scatterChart");
        assert_eq!(def.part, "xl/charts/chart1.xml");
        assert_eq!(def.drawing_part.as_deref(), Some("xl/drawings/drawing1.xml"));
        assert_eq!(raw_type_for("area"), "areaChart");
        assert_eq!(raw_type_for("doughnut"), "doughnutChart");
    }
}
