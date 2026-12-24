use super::*;
use crate::engine::value::CellValue;
use crate::types::{
    CellData, ChartAnchor, ChartConfig, ChartDataset, ChartDefinition, ChartOptions,
    ChartPosition, ChartSeries, Worksheet,
};
use std::collections::HashMap;

fn number_cell(value: f64) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: Some(CellValue::Number(value)),
        ..CellData::default()
    }
}

fn text_cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: Some(CellValue::Text(value.to_string())),
        ..CellData::default()
    }
}

fn worksheet(name: &str, cells: Vec<(&str, CellData)>) -> Worksheet {
    Worksheet {
        name: name.to_string(),
        data: cells
            .into_iter()
            .map(|(key, cell)| (key.to_string(), cell))
            .collect::<HashMap<_, _>>(),
        ..Worksheet::default()
    }
}

fn chart(data_range: &str, label_range: &str, series: usize) -> ChartConfig {
    ChartConfig {
        id: "chart-1".to_string(),
        chart_type: "bar".to_string(),
        title: "Revenue".to_string(),
        data_range: data_range.to_string(),
        label_range: label_range.to_string(),
        position: ChartPosition {
            row: 0,
            col: 0,
            width: 300,
            height: 180,
        },
        options: ChartOptions::default(),
        datasets: (0..series)
            .map(|_| ChartDataset {
                label: String::new(),
                data: Vec::new(),
                color: "#3b82f6".to_string(),
                background_color: None,
            })
            .collect(),
        labels: Vec::new(),
        definition: None,
    }
}

fn defined_chart() -> ChartConfig {
    let mut cfg = chart(
        "'Monthly'!$B$2:$B$3,'Monthly'!$C$2:$C$3",
        "'Monthly'!$A$2:$A$3",
        2,
    );
    cfg.datasets[0].label = "Sales".to_string();
    cfg.datasets[0].color = "#111111".to_string();
    cfg.datasets[1].label = "Cost".to_string();
    cfg.datasets[1].color = "#222222".to_string();
    let position = cfg.position.clone();
    cfg.definition = Some(ChartDefinition {
        part: "xl/charts/chart1.xml".to_string(),
        drawing_part: Some("xl/drawings/drawing1.xml".to_string()),
        anchor: Some(ChartAnchor {
            from_row: 5,
            from_col: 1,
            to_row: Some(13),
            to_col: Some(7),
        }),
        position: Some(position),
        raw_type: "barChart".to_string(),
        chart_type: "bar".to_string(),
        title: "Revenue".to_string(),
        legend_position: Some("r".to_string()),
        series: vec![
            ChartSeries {
                name: Some("Sales".to_string()),
                name_ref: Some("'Monthly'!$B$1".to_string()),
                categories_ref: Some("'Monthly'!$A$2:$A$3".to_string()),
                values_ref: Some("'Monthly'!$B$2:$B$3".to_string()),
                categories: vec!["Jan".to_string(), "Feb".to_string()],
                values: vec![-40.0, 80.0],
                dangling: false,
            },
            ChartSeries {
                name: Some("Cost".to_string()),
                name_ref: Some("'Monthly'!$C$1".to_string()),
                categories_ref: Some("'Monthly'!$A$2:$A$3".to_string()),
                values_ref: Some("'Monthly'!$C$2:$C$3".to_string()),
                categories: vec!["Jan".to_string(), "Feb".to_string()],
                values: vec![5.0, 12.0],
                dangling: false,
            },
        ],
        passthrough: Default::default(),
    });
    cfg
}

fn monthly_sheet() -> Worksheet {
    worksheet(
        "Monthly",
        vec![
            ("0,0", text_cell("Month")),
            ("0,1", text_cell("Sales")),
            ("0,2", text_cell("Cost")),
            ("1,0", text_cell("Jan")),
            ("1,1", number_cell(-40.0)),
            ("1,2", number_cell(5.0)),
            ("2,0", text_cell("Feb")),
            ("2,1", number_cell(80.0)),
            ("2,2", number_cell(12.0)),
        ],
    )
}

#[test]
fn splits_concatenated_multi_series_spec() {
    let tokens = split_range_tokens("'Monthly'!$B$5:$B$28'Monthly'!$E$5:$E$28");
    assert_eq!(tokens.len(), 2, "tokens: {tokens:?}");
    assert_eq!(tokens[0], "'Monthly'!$B$5:$B$28");
    assert_eq!(tokens[1], "'Monthly'!$E$5:$E$28");
}

#[test]
fn splits_comma_separated_multi_series_spec() {
    let tokens = split_range_tokens("'Monthly'!$B$5:$B$28, 'Monthly'!$E$5:$E$28");
    assert_eq!(
        tokens,
        vec!["'Monthly'!$B$5:$B$28", "'Monthly'!$E$5:$E$28"]
    );
}

#[test]
fn reversed_and_malformed_cell_ranges_are_normalized_and_rejected() {
    assert_eq!(
        parse_range_token("Data!G4:G2"),
        Some(("Data".to_string(), 1, 6, 3, 6))
    );
    assert_eq!(parse_range_token("Data!A1:B2extra"), None);
    assert_eq!(
        parse_range_token("'Bob''s Sheet'!$C$3:$B$1"),
        Some(("Bob's Sheet".to_string(), 0, 1, 2, 2))
    );
}

#[test]
fn parses_quoted_and_plain_tokens() {
    assert_eq!(
        parse_range_token("'Pivots'!$B$5:$B$9"),
        Some(("Pivots".to_string(), 4, 1, 8, 1))
    );
    assert_eq!(
        parse_range_token("'Bob''s Sheet'!$A$1:$A$2"),
        Some(("Bob's Sheet".to_string(), 0, 0, 1, 0))
    );
    assert_eq!(
        parse_range_token("Data!G2:G4"),
        Some(("Data".to_string(), 1, 6, 3, 6))
    );
}

#[test]
fn refills_empty_chart_series() {
    let mut dashboard = worksheet("Dashboard", vec![]);
    dashboard.charts = Some(vec![chart("'Pivots'!$B$5:$B$6", "'Pivots'!$A$5:$A$6", 1)]);
    let pivots = worksheet(
        "Pivots",
        vec![
            ("4,0", text_cell("North")),
            ("5,0", text_cell("South")),
            ("4,1", number_cell(10.0)),
            ("5,1", number_cell(20.0)),
        ],
    );
    let mut sheets = vec![dashboard, pivots];
    assert_eq!(refresh_chart_data(&mut sheets), 1);
    let chart = &sheets[0].charts.as_ref().expect("charts")[0];
    assert_eq!(chart.datasets[0].data, vec![10.0, 20.0]);
    assert_eq!(chart.labels, vec!["North", "South"]);
}

#[test]
fn keeps_charts_that_already_have_data_without_a_definition() {
    let mut dashboard = worksheet("Dashboard", vec![]);
    let mut existing = chart("'Pivots'!$B$5:$B$6", "'Pivots'!$A$5:$A$6", 1);
    existing.datasets[0].data = vec![3.0];
    dashboard.charts = Some(vec![existing]);
    let mut sheets = vec![dashboard];
    assert_eq!(refresh_chart_data(&mut sheets), 0);
}

#[test]
fn refresh_preserves_named_series_refs_colors_and_bindings() {
    let mut dashboard = worksheet("Dashboard", vec![]);
    dashboard.charts = Some(vec![defined_chart()]);
    let mut sheets = vec![dashboard, monthly_sheet()];
    assert_eq!(refresh_chart_data(&mut sheets), 1);
    let refreshed = &sheets[0].charts.as_ref().expect("charts")[0];
    assert_eq!(refreshed.datasets[0].label, "Sales");
    assert_eq!(refreshed.datasets[0].color, "#111111");
    assert_eq!(refreshed.datasets[1].label, "Cost");
    assert_eq!(refreshed.datasets[1].color, "#222222");
    assert_eq!(refreshed.datasets[0].data, vec![-40.0, 80.0]);
    assert_eq!(refreshed.labels, vec!["Jan", "Feb"]);
    let definition = refreshed.definition.as_ref().expect("definition");
    assert_eq!(definition.part, "xl/charts/chart1.xml");
    assert_eq!(definition.series[0].name.as_deref(), Some("Sales"));
    assert_eq!(
        definition.series[1].values_ref.as_deref(),
        Some("'Monthly'!$C$2:$C$3")
    );
    assert_eq!(definition.anchor.map(|anchor| anchor.from_row), Some(5));
    assert!(!definition.is_degraded());
}

#[test]
fn refresh_updates_changed_source_values_for_workbook_backed_chart() {
    let mut dashboard = worksheet("Dashboard", vec![]);
    dashboard.charts = Some(vec![defined_chart()]);
    let mut monthly = monthly_sheet();
    monthly.data.insert("1,1".to_string(), number_cell(-99.0));
    let mut sheets = vec![dashboard, monthly];
    assert_eq!(refresh_chart_data(&mut sheets), 1);
    let chart = &sheets[0].charts.as_ref().expect("charts")[0];
    assert_eq!(chart.datasets[0].data, vec![-99.0, 80.0]);
    assert_eq!(
        chart.definition.as_ref().expect("definition").series[0].values,
        vec![-99.0, 80.0]
    );
}

#[test]
fn missing_named_sheet_marks_series_dangling_without_reading_owner_sheet() {
    let mut dashboard = worksheet(
        "Dashboard",
        vec![("0,0", number_cell(777.0)), ("1,0", number_cell(888.0))],
    );
    let mut cfg = defined_chart();
    if let Some(definition) = cfg.definition.as_mut() {
        for series in &mut definition.series {
            series.values_ref = Some("'Missing'!$B$2:$B$3".to_string());
            series.categories_ref = Some("'Missing'!$A$2:$A$3".to_string());
        }
    }
    dashboard.charts = Some(vec![cfg]);
    let mut sheets = vec![dashboard];
    assert!(refresh_chart_data(&mut sheets) >= 1);
    let chart = &sheets[0].charts.as_ref().expect("charts")[0];
    assert!(chart.datasets.iter().all(|dataset| dataset.data.is_empty()));
    let definition = chart.definition.as_ref().expect("definition");
    assert!(definition.is_degraded());
    assert!(
        definition
            .series
            .iter()
            .all(|series| series.values.is_empty())
    );
    assert!(chart.labels.is_empty());
}

#[test]
fn refresh_updates_series_name_from_name_ref_and_keeps_it_when_missing() {
    let mut dashboard = worksheet("Dashboard", vec![]);
    dashboard.charts = Some(vec![defined_chart()]);
    let mut monthly = monthly_sheet();
    monthly
        .data
        .insert("0,1".to_string(), text_cell("Revenue"));
    let mut sheets = vec![dashboard, monthly];
    assert_eq!(refresh_chart_data(&mut sheets), 1);
    let chart = &sheets[0].charts.as_ref().expect("charts")[0];
    assert_eq!(chart.datasets[0].label, "Revenue");
    let definition = chart.definition.as_ref().expect("definition");
    assert_eq!(definition.series[0].name.as_deref(), Some("Revenue"));
    assert_eq!(
        definition.series[0].name_ref.as_deref(),
        Some("'Monthly'!$B$1")
    );

    let mut missing = worksheet("Dashboard", vec![]);
    let mut cfg = defined_chart();
    cfg.labels = vec!["Jan".to_string(), "Feb".to_string()];
    // The fixture represents an already-refreshed chart, so the missing name
    // reference is the only thing refresh evaluates and nothing needs updating.
    cfg.datasets[0].data = vec![-40.0, 80.0];
    cfg.datasets[1].data = vec![5.0, 12.0];
    if let Some(definition) = cfg.definition.as_mut() {
        definition.series[0].name_ref = Some("'Gone'!$B$1".to_string());
    }
    missing.charts = Some(vec![cfg]);
    let mut sheets = vec![missing, monthly_sheet()];
    assert_eq!(refresh_chart_data(&mut sheets), 0);
    let chart = &sheets[0].charts.as_ref().expect("charts")[0];
    assert_eq!(chart.datasets[0].label, "Sales");
    assert_eq!(
        chart
            .definition
            .as_ref()
            .and_then(|definition| definition.series[0].name.as_deref()),
        Some("Sales")
    );
}

#[test]
fn refresh_resolves_union_value_refs_and_reversed_ranges() {
    let mut dashboard = worksheet("Dashboard", vec![]);
    let mut cfg = defined_chart();
    if let Some(definition) = cfg.definition.as_mut() {
        definition.series.truncate(1);
        definition.series[0].values_ref =
            Some("'Monthly'!$B$3:$B$2,'Monthly'!$B$2:$B$2".to_string());
    }
    dashboard.charts = Some(vec![cfg]);
    let mut sheets = vec![dashboard, monthly_sheet()];
    assert_eq!(refresh_chart_data(&mut sheets), 1);
    let chart = &sheets[0].charts.as_ref().expect("charts")[0];
    assert_eq!(chart.datasets.len(), 1);
    assert_eq!(chart.datasets[0].data, vec![-40.0, 80.0, -40.0]);
    assert_eq!(chart.labels, vec!["Jan", "Feb"]);
}
