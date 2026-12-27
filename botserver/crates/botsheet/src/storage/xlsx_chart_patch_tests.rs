//! Preserve-path chart edit tests (#4214).

use crate::storage::{
    convert_to_xlsx, import_spreadsheet_bytes, produce_xlsx, XlsxPlan,
};
use crate::types::{
    CellData, ChartConfig, ChartDataset, ChartOptions, ChartPosition, Spreadsheet, Worksheet,
};
use std::collections::HashMap;

fn cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..CellData::default()
    }
}

fn chart_spreadsheet() -> Spreadsheet {
    let mut data = HashMap::new();
    for (key, value) in [
        ("0,0", "Month"),
        ("0,1", "Sales"),
        ("0,2", "Cost"),
        ("1,0", "Jan"),
        ("1,1", "-40"),
        ("1,2", "5"),
        ("2,0", "Feb"),
        ("2,1", "80"),
        ("2,2", "12"),
    ] {
        data.insert(key.to_string(), cell(value));
    }
    let mut worksheet = Worksheet {
        name: "Planilha1".to_string(),
        data,
        ..Worksheet::default()
    };
    worksheet.charts = Some(vec![ChartConfig {
        id: "chart-4214".to_string(),
        chart_type: "bar".to_string(),
        title: "Sales".to_string(),
        data_range: "A1:C3".to_string(),
        label_range: "A2:A3".to_string(),
        position: ChartPosition {
            row: 5,
            col: 1,
            width: 400,
            height: 300,
        },
        options: ChartOptions::default(),
        datasets: vec![
            ChartDataset {
                label: "Sales".to_string(),
                data: vec![-40.0, 80.0],
                color: "#3b82f6".to_string(),
                background_color: None,
            },
            ChartDataset {
                label: "Cost".to_string(),
                data: vec![5.0, 12.0],
                color: "#ef4444".to_string(),
                background_color: None,
            },
        ],
        labels: vec!["Jan".to_string(), "Feb".to_string()],
        definition: None,
    }]);
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.worksheets = vec![worksheet];
    sheet
}

#[test]
fn preserve_path_regenerates_scatter_with_xy_refs() {
    let base = chart_spreadsheet();
    let package = convert_to_xlsx(&base).expect("initial xlsx");
    let mut imported = import_spreadsheet_bytes(&package, "chart.xlsx", "owner")
        .expect("import chart package");
    imported.source_bytes = Some(package.clone());
    let chart = imported.worksheets[0]
        .charts
        .as_mut()
        .and_then(|charts| charts.first_mut())
        .expect("imported chart");
    let part = chart
        .definition
        .as_ref()
        .expect("definition")
        .part
        .clone();
    chart.chart_type = "scatter".to_string();
    if let Some(definition) = chart.definition.as_mut() {
        definition.chart_type = "scatter".to_string();
        definition.raw_type = "scatterChart".to_string();
    }
    let produced = produce_xlsx(&imported).expect("preserve export");
    assert_eq!(produced.plan, XlsxPlan::Preserve);
    let entries = botcore::office_zip::read_entries(&produced.bytes).expect("entries");
    let xml = entries
        .iter()
        .find(|(name, _)| name == &part)
        .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
        .expect("chart part regenerated");
    assert!(xml.contains("<c:scatterChart"), "{xml}");
    assert!(xml.contains("<c:xVal>") && xml.contains("<c:yVal>"), "{xml}");
}

#[test]
fn preserve_path_patches_title_without_dropping_chart_bindings() {
    let base = chart_spreadsheet();
    let package = convert_to_xlsx(&base).expect("initial xlsx");
    let mut imported = import_spreadsheet_bytes(&package, "chart.xlsx", "owner")
        .expect("import chart package");
    imported.source_bytes = Some(package.clone());
    let chart = imported.worksheets[0]
        .charts
        .as_mut()
        .and_then(|charts| charts.first_mut())
        .expect("imported chart");
    assert!(chart.definition.is_some(), "imported chart is workbook-backed");
    assert_eq!(chart.definition.as_ref().expect("definition").series.len(), 2);
    let part = chart
        .definition
        .as_ref()
        .expect("definition")
        .part
        .clone();
    chart.title = "Edited title".to_string();

    let produced = produce_xlsx(&imported).expect("preserve export");
    assert_eq!(produced.plan, XlsxPlan::Preserve);
    let entries = botcore::office_zip::read_entries(&produced.bytes).expect("entries");
    let chart_xml = entries
        .iter()
        .find(|(name, _)| name == &part)
        .map(|(_, data)| String::from_utf8_lossy(data).into_owned())
        .expect("chart part preserved");
    assert!(chart_xml.contains("Edited title"), "{chart_xml}");
    assert!(chart_xml.contains("Sales") && chart_xml.contains("Cost"), "{chart_xml}");
    let pivots = crate::storage::xlsx_pivots::extract_pivots(&produced.bytes)
        .expect("package still valid");
    assert!(pivots.is_empty());
}
