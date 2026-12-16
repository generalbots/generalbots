//! Export regression tests for `xlsx_write_charts`.

use crate::storage::chart_read::resolve_chart_data;
use crate::types::{
    CellData, ChartAnchor, ChartConfig, ChartDataset, ChartDefinition, ChartOptions,
    ChartPosition, ChartSeries, Worksheet,
};
use std::collections::HashMap;
use std::io::{Cursor, Read};

fn cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn chart_worksheet() -> Worksheet {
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
    Worksheet {
        name: "Planilha1".to_string(),
        data,
        ..Worksheet::default()
    }
}

fn chart_entries(bytes: &[u8]) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        let name = file.name().unwrap_or_default().to_string();
        if name.starts_with("xl/charts/chart") && name.ends_with(".xml") {
            let mut xml = String::new();
            file.read_to_string(&mut xml).expect("chart xml");
            return xml;
        }
    }
    panic!("no chart part written");
}

fn position() -> ChartPosition {
    ChartPosition {
        row: 6,
        col: 1,
        width: 400,
        height: 300,
    }
}

#[test]
fn regenerated_export_writes_named_series_and_sheet_bindings() {
    let worksheet = chart_worksheet();
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4214".to_string();
    let mut ws = worksheet.clone();
    ws.charts = Some(vec![ChartConfig {
        id: "chart-1".to_string(),
        chart_type: "bar".to_string(),
        title: "Sales".to_string(),
        data_range: "A1:C3".to_string(),
        label_range: "A2:A3".to_string(),
        position: position(),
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
    sheet.worksheets = vec![ws];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let xml = chart_entries(&bytes);
    assert!(xml.contains("Sales"), "{xml}");
    assert!(xml.contains("Cost"), "{xml}");
    assert!(xml.contains("Planilha1!$B$2:$B$3"), "{xml}");
    assert!(xml.contains("Planilha1!$C$2:$C$3"), "{xml}");
    assert!(xml.contains("Planilha1!$A$2:$A$3"), "{xml}");
}

#[test]
fn regenerated_export_keeps_imported_source_sheet_name_and_ref_bindings() {
    let worksheet = chart_worksheet();
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4214-refs".to_string();
    let mut ws = worksheet.clone();
    ws.charts = Some(vec![ChartConfig {
        id: "chart-refs".to_string(),
        chart_type: "bar".to_string(),
        title: "Cross".to_string(),
        data_range: "'Other Sheet'!$B$2:$B$3".to_string(),
        label_range: "'Other Sheet'!$A$2:$A$3".to_string(),
        position: position(),
        options: ChartOptions::default(),
        datasets: vec![ChartDataset {
            label: "Sales".to_string(),
            data: vec![10.0, 20.0],
            color: "#3b82f6".to_string(),
            background_color: None,
        }],
        labels: vec!["Jan".to_string(), "Feb".to_string()],
        definition: Some(ChartDefinition {
            part: "xl/charts/chart1.xml".to_string(),
            drawing_part: Some("xl/drawings/drawing1.xml".to_string()),
            anchor: Some(ChartAnchor {
                from_row: 6,
                from_col: 1,
                to_row: Some(14),
                to_col: Some(8),
            }),
            position: Some(position()),
            raw_type: "barChart".to_string(),
            chart_type: "bar".to_string(),
            title: "Cross".to_string(),
            legend_position: Some("r".to_string()),
            series: vec![ChartSeries {
                name: Some("Sales".to_string()),
                name_ref: Some("'Other Sheet'!$B$1".to_string()),
                categories_ref: Some("'Other Sheet'!$A$2:$A$3".to_string()),
                values_ref: Some("'Other Sheet'!$B$2:$B$3".to_string()),
                categories: vec!["Jan".to_string(), "Feb".to_string()],
                values: vec![10.0, 20.0],
                dangling: false,
            }],
            passthrough: Default::default(),
        }),
    }]);
    let other = Worksheet {
        name: "Other Sheet".to_string(),
        ..Worksheet::default()
    };
    sheet.worksheets = vec![ws, other];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let xml = chart_entries(&bytes);
    assert!(xml.contains("Other Sheet"), "{xml}");
    assert!(xml.contains("$B$2:$B$3"), "{xml}");
    assert!(xml.contains("$A$2:$A$3"), "{xml}");
    assert!(xml.contains("$B$1"), "{xml}");
    assert!(!xml.contains("Planilha1!$B$2:$B$3"), "{xml}");
}

#[test]
fn regenerated_export_keeps_other_sheet_range_for_ui_created_chart() {
    let worksheet = chart_worksheet();
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4214-cross".to_string();
    let mut ws = worksheet.clone();
    ws.charts = Some(vec![ChartConfig {
        id: "chart-cross".to_string(),
        chart_type: "bar".to_string(),
        title: "Cross".to_string(),
        data_range: "'Other Sheet'!A1:C3".to_string(),
        label_range: "'Other Sheet'!$A$2:$A$3".to_string(),
        position: position(),
        options: ChartOptions::default(),
        datasets: vec![
            ChartDataset {
                label: "Sales".to_string(),
                data: vec![10.0, 20.0],
                color: "#3b82f6".to_string(),
                background_color: None,
            },
            ChartDataset {
                label: "Cost".to_string(),
                data: vec![5.0, 7.0],
                color: "#ef4444".to_string(),
                background_color: None,
            },
        ],
        labels: vec!["Jan".to_string(), "Feb".to_string()],
        definition: None,
    }]);
    let other = Worksheet {
        name: "Other Sheet".to_string(),
        ..Worksheet::default()
    };
    sheet.worksheets = vec![ws, other];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let xml = chart_entries(&bytes);
    assert!(xml.contains("Other Sheet"), "{xml}");
    assert!(xml.contains("$B$2:$B$3"), "{xml}");
    assert!(xml.contains("$C$2:$C$3"), "{xml}");
    assert!(xml.contains("$A$2:$A$3"), "{xml}");
    assert!(xml.contains("$B$1"), "{xml}");
    assert!(xml.contains("$C$1"), "{xml}");
}

#[test]
fn regenerated_export_writes_scatter_x_and_y_pairs() {
    let worksheet = chart_worksheet();
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4214-scatter".to_string();
    let mut ws = worksheet.clone();
    ws.charts = Some(vec![ChartConfig {
        id: "chart-scatter".to_string(),
        chart_type: "scatter".to_string(),
        title: "Scatter".to_string(),
        data_range: "B1:C3".to_string(),
        label_range: "A2:A3".to_string(),
        position: position(),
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
    sheet.worksheets = vec![ws];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let xml = chart_entries(&bytes);
    assert!(xml.contains("scatterChart"), "{xml}");
    assert!(xml.contains("xVal"), "{xml}");
    assert!(xml.contains("yVal"), "{xml}");
    assert!(xml.contains("Planilha1!$A$2:$A$3"), "{xml}");
    assert!(xml.contains("Planilha1!$B$2:$B$3"), "{xml}");
    assert!(xml.contains("Planilha1!$C$2:$C$3"), "{xml}");
}

#[test]
fn first_column_header_does_not_become_a_category_column() {
    let mut data = HashMap::new();
    for (key, value) in [
        ("0,1", "Sales"),
        ("0,2", "Cost"),
        ("1,1", "10"),
        ("1,2", "5"),
        ("2,1", "20"),
        ("2,2", "7"),
    ] {
        data.insert(key.to_string(), cell(value));
    }
    let worksheet = Worksheet {
        name: "Planilha1".to_string(),
        data,
        ..Worksheet::default()
    };
    let resolved = resolve_chart_data(
        "B1:C3",
        None,
        0,
        std::slice::from_ref(&worksheet),
    );
    assert_eq!(resolved.series.len(), 2);
    assert_eq!(resolved.series[0].name.as_deref(), Some("Sales"));
    assert_eq!(resolved.series[1].name.as_deref(), Some("Cost"));
    assert_eq!(resolved.series[0].values, vec![10.0, 20.0]);
    assert_eq!(resolved.series[1].values, vec![5.0, 7.0]);
}
