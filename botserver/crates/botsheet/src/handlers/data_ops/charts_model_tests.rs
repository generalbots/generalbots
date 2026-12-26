//! Chart model helper tests split from `charts_model.rs`.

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
fn series_config_preserves_order_names_and_source_sheet_bindings() {
    use crate::types::Worksheet;
    use std::collections::HashMap;
    let mut data = HashMap::new();
    for (key, value) in [
        ("1,0", "-40"),
        ("2,0", "80"),
        ("1,1", "5"),
        ("2,1", "12"),
        ("1,3", "Jan"),
        ("2,3", "Feb"),
    ] {
        data.insert(
            key.to_string(),
            crate::types::CellData {
                value: Some(value.to_string()),
                ..crate::types::CellData::default()
            },
        );
    }
    let worksheets = vec![
        Worksheet {
            name: "Sheet1".to_string(),
            ..Worksheet::default()
        },
        Worksheet {
            name: "Other".to_string(),
            data,
            ..Worksheet::default()
        },
    ];
    let fallback = resolving_series();
    let raw = serde_json::json!([
        { "label": "Cost Custom", "values": "'Other'!B2:B3" },
        { "label": "Sales", "values": "'Other'!A2:A3" }
    ]);
    let resolved = resolved_from_series_config(
        &raw,
        &fallback,
        Some("'Other'!D2:D3"),
        0,
        &worksheets,
    )
    .expect("series config resolves");
    assert_eq!(resolved.series.len(), 2);
    assert_eq!(resolved.series[0].name.as_deref(), Some("Cost Custom"));
    assert_eq!(
        resolved.series[0].values_ref.as_deref(),
        Some("Other!$B$2:$B$3")
    );
    assert_eq!(resolved.series[1].name.as_deref(), Some("Sales"));
    assert_eq!(
        resolved.series[1].values_ref.as_deref(),
        Some("Other!$A$2:$A$3")
    );
    assert_eq!(
        resolved.series[0].categories_ref.as_deref(),
        Some("Other!$D$2:$D$3")
    );
    assert_eq!(resolved.labels, vec!["Jan", "Feb"]);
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
