//! Tests for the chart fidelity report (#3193).

use super::*;
use crate::types::chart::{ChartAnchor, ChartDefinition, ChartPassthrough, ChartSeries};
use crate::types::core::{ChartConfig, ChartOptions, ChartPosition, Worksheet};

fn definition(title: &str, dangling: bool) -> ChartDefinition {
    ChartDefinition {
        part: "xl/charts/chart1.xml".to_string(),
        drawing_part: Some("xl/drawings/drawing1.xml".to_string()),
        anchor: Some(ChartAnchor {
            from_row: 6,
            from_col: 1,
            to_row: Some(20),
            to_col: Some(8),
        }),
        position: Some(ChartPosition {
            row: 6,
            col: 1,
            width: 300,
            height: 180,
        }),
        raw_type: "barChart".to_string(),
        chart_type: "bar".to_string(),
        title: title.to_string(),
        legend_position: Some("b".to_string()),
        series: vec![ChartSeries {
            name: Some("Vendas".to_string()),
            name_ref: Some("Planilha1!$A$2".to_string()),
            categories_ref: Some("Planilha1!$B$1:$E$1".to_string()),
            values_ref: Some("Planilha1!$B$2:$E$2".to_string()),
            categories: vec!["Jan".to_string(), "Fev".to_string()],
            values: if dangling {
                Vec::new()
            } else {
                vec![110.0, 150.0]
            },
            dangling,
        }],
        passthrough: ChartPassthrough {
            axes: true,
            data_labels: false,
            style: false,
        },
    }
}

fn worksheet_with(chart: ChartDefinition) -> Worksheet {
    let mut worksheet = Worksheet::default();
    worksheet.name = "Planilha1".to_string();
    worksheet.charts = Some(vec![ChartConfig {
        id: "chart-1".to_string(),
        chart_type: chart.chart_type.clone(),
        title: chart.title.clone(),
        data_range: chart.data_range().unwrap_or_default().to_string(),
        label_range: chart.label_range().unwrap_or_default().to_string(),
        position: ChartPosition {
            row: 6,
            col: 1,
            width: 300,
            height: 180,
        },
        options: ChartOptions::default(),
        datasets: Vec::new(),
        labels: Vec::new(),
        definition: Some(chart),
    }]);
    worksheet
}

#[test]
fn names_modelled_and_passthrough_features() {
    let report = ChartReport::from_worksheets(&[worksheet_with(definition("Vendas", false))])
        .expect("a chart report");
    assert_eq!(report.charts, 1);
    assert_eq!(
        report.fidelity(ChartFeature::Definition),
        Some(ContentFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(ChartFeature::Title),
        Some(ContentFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(ChartFeature::Range),
        Some(ContentFidelity::Modelled)
    );
    assert_eq!(
        report.fidelity(ChartFeature::Axes),
        Some(ContentFidelity::Passthrough),
        "axes only survive as package bytes"
    );
    assert_eq!(report.badge(), "charts:partial");
    let summary = report.summary();
    assert!(summary.contains("charts=1"), "{summary}");
    assert!(summary.contains("axes=1"), "{summary}");
    assert!(summary.contains("missing=[]"), "{summary}");
}

#[test]
fn a_dangling_series_range_is_reported_not_panicked() {
    let report = ChartReport::from_worksheets(&[worksheet_with(definition("Vendas", true))])
        .expect("a chart report");
    assert!(report.is_degraded());
    assert_eq!(report.badge(), "charts:degraded");
    assert_eq!(
        report.fidelity(ChartFeature::Range),
        Some(ContentFidelity::Missing)
    );
    assert_eq!(report.warnings.len(), 1);
    assert!(
        report.warnings[0].contains("chart1.xml"),
        "the warning names the part: {:?}",
        report.warnings
    );
}

#[test]
fn no_charts_means_no_report() {
    assert!(ChartReport::from_worksheets(&[Worksheet::default()]).is_none());
}

#[test]
fn the_report_round_trips_through_json() {
    let report = ChartReport::from_worksheets(&[worksheet_with(definition("Vendas", false))])
        .expect("a chart report");
    let encoded = serde_json::to_string(&report).unwrap_or_default();
    let decoded: ChartReport = serde_json::from_str(&encoded).unwrap_or_default();
    assert_eq!(decoded, report);
    assert!(
        encoded.contains("\"passthrough\""),
        "machine tokens stay stable: {encoded}"
    );
}
