//! Advanced regenerated-export and re-import tests (#4214).

use crate::types::{
    CellData, ChartConfig, ChartDataset, ChartOptions, ChartPosition, Worksheet,
};
use std::collections::HashMap;
use std::io::{Cursor, Read};

fn cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        ..CellData::default()
    }
}

fn position() -> ChartPosition {
    ChartPosition {
        row: 6,
        col: 1,
        width: 400,
        height: 300,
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

fn part_text(bytes: &[u8], wanted: &str) -> String {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).expect("zip");
    for index in 0..archive.len() {
        let mut file = archive.by_index(index).expect("entry");
        if file.name().unwrap_or_default() == wanted {
            let mut text = String::new();
            file.read_to_string(&mut text).expect("part text");
            return text;
        }
    }
    panic!("missing part {wanted}");
}

fn advanced_sheet() -> Worksheet {
    let mut data = HashMap::new();
    for (key, value) in [
        ("0,0", "Month"),
        ("0,1", "Sales"),
        ("0,2", "Cost"),
        ("1,0", "Jan"),
        ("1,1", "-40"),
        ("1,2", "5"),
        ("2,0", "Feb"),
        ("2,1", "150"),
    ] {
        data.insert(key.to_string(), cell(value));
    }
    data.insert(
        "2,2".to_string(),
        CellData {
            value: Some("300".to_string()),
            typed: Some(botsheet_core::engine::value::CellValue::Number(300.0)),
            formula: Some("=B3*2".to_string()),
            ..CellData::default()
        },
    );
    Worksheet {
        name: "Sheet1".to_string(),
        data,
        ..Worksheet::default()
    }
}

fn advanced_chart() -> ChartConfig {
    let mut extra = std::collections::BTreeMap::new();
    extra.insert("legend".to_string(), serde_json::json!("right"));
    extra.insert("dataLabels".to_string(), serde_json::json!(true));
    extra.insert("xTitle".to_string(), serde_json::json!("Month"));
    extra.insert("yTitle".to_string(), serde_json::json!("Amount"));
    extra.insert("axisUnit".to_string(), serde_json::json!("units"));
    extra.insert("numberFormat".to_string(), serde_json::json!("#,##0"));
    extra.insert("missing".to_string(), serde_json::json!("zero"));
    extra.insert("min".to_string(), serde_json::json!("-100"));
    extra.insert("max".to_string(), serde_json::json!("400"));
    extra.insert(
        "seriesConfig".to_string(),
        serde_json::json!([
            {
                "label": "Sales",
                "values": "Sheet1!$B$2:$B$3",
                "color": "#2563eb",
                "type": "auto",
                "axis": "primary",
                "format": ""
            },
            {
                "label": "Cost",
                "values": "Sheet1!$C$2:$C$3",
                "color": "#112233",
                "type": "line",
                "axis": "secondary",
                "format": "0.0"
            }
        ]),
    );
    ChartConfig {
        id: "chart-advanced".to_string(),
        chart_type: "clustered-column".to_string(),
        title: "WB Advanced 4214".to_string(),
        data_range: "A1:C3".to_string(),
        label_range: "Sheet1!$A$2:$A$3".to_string(),
        position: position(),
        options: ChartOptions {
            show_legend: true,
            show_grid: true,
            stacked: false,
            legend_position: Some("r".to_string()),
            x_axis_title: Some("Month".to_string()),
            y_axis_title: Some("Amount".to_string()),
            extra,
        },
        datasets: vec![
            ChartDataset {
                label: "Sales".to_string(),
                data: vec![-40.0, 150.0],
                color: "#2563eb".to_string(),
                background_color: None,
            },
            ChartDataset {
                label: "Cost".to_string(),
                data: vec![5.0, 300.0],
                color: "#112233".to_string(),
                background_color: None,
            },
        ],
        labels: vec!["Jan".to_string(), "Feb".to_string()],
        definition: None,
    }
}

#[test]
fn regenerated_export_preserves_advanced_chart_options_and_formula_cache() {
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4214-advanced".to_string();
    let mut ws = advanced_sheet();
    ws.charts = Some(vec![advanced_chart()]);
    sheet.worksheets = vec![ws];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");

    let sheet_xml = part_text(&bytes, "xl/worksheets/sheet1.xml");
    assert!(
        sheet_xml.contains("<f>B3*2</f>") && sheet_xml.contains("<v>300</v>"),
        "formula cache must be written: {sheet_xml}"
    );

    let xml = chart_entries(&bytes);
    assert!(
        xml.contains(r#"<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>"#),
        "{xml}"
    );
    assert!(!xml.contains(r#"<c:grouping val="stacked"/>"#), "{xml}");
    assert!(xml.contains("<c:lineChart>"), "{xml}");
    assert!(xml.contains(r#"<a:srgbClr val="112233"/>"#), "{xml}");
    assert!(xml.contains(r#"<a:srgbClr val="2563eb"/>"#), "{xml}");
    assert!(xml.contains(r#"formatCode="0.0""#), "{xml}");
    assert!(xml.contains(r#"formatCode="#,##0""#), "{xml}");
    assert!(xml.contains(r#"<c:showVal val="1"/>"#), "{xml}");
    assert!(xml.contains("<a:t>units</a:t>"), "{xml}");
    assert!(xml.contains("<a:t>Month</a:t>"), "{xml}");
    assert!(xml.contains("<a:t>Amount</a:t>"), "{xml}");
    assert!(xml.contains("<c:v>300</c:v>"), "{xml}");
    assert!(xml.contains("<c:v>150</c:v>"), "{xml}");
    assert!(xml.contains(r#"<c:legendPos val="r"/>"#), "{xml}");
    assert!(xml.contains("<c:majorGridlines"), "{xml}");
    assert!(xml.contains(r#"<c:dispBlanksAs val="zero"/>"#), "{xml}");
    assert!(xml.contains(r#"<c:max val="400"/>"#), "{xml}");
    assert!(xml.contains(r#"<c:min val="-100"/>"#), "{xml}");

    let imported = crate::storage::import_spreadsheet_bytes(&bytes, "advanced.xlsx", "owner")
        .expect("re-import");
    let charts = imported.worksheets[0]
        .charts
        .as_ref()
        .expect("charts re-imported");
    assert_eq!(charts.len(), 1, "no duplicate chart layers/parts");
    let chart = &charts[0];
    assert_eq!(chart.chart_type, "clustered-column");
    assert!(chart.options.show_legend, "legend option survives re-import");
    assert!(chart.options.show_grid, "grid option survives re-import");
    assert!(!chart.options.stacked, "combo bar grouping stays clustered");
    let definition = chart.definition.as_ref().expect("chart definition re-imported");
    assert_eq!(definition.raw_type, "barChart");
    assert_eq!(definition.chart_type, "clustered-column");
    assert_eq!(definition.series.len(), 2);
    assert_eq!(
        chart.options.extra.get("dataLabels").and_then(|v| v.as_bool()),
        Some(true)
    );
    assert_eq!(
        chart.options.extra.get("axisUnit").and_then(|v| v.as_str()),
        Some("units")
    );
    assert_eq!(
        chart.options.extra.get("legend").and_then(|v| v.as_str()),
        Some("right")
    );
    let configs = chart
        .options
        .extra
        .get("seriesConfig")
        .and_then(|v| v.as_array())
        .expect("series config re-imported");
    assert_eq!(configs.len(), 2);
    assert_eq!(configs[1].get("type").and_then(|v| v.as_str()), Some("line"));
    assert_eq!(
        configs[1].get("axis").and_then(|v| v.as_str()),
        Some("secondary")
    );
    assert_eq!(
        configs[1].get("format").and_then(|v| v.as_str()),
        Some("0.0")
    );
    assert_eq!(chart.datasets[1].data, vec![5.0, 300.0]);
}

#[test]
fn regenerated_export_has_no_duplicate_chart_package_parts() {
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4214-parts".to_string();
    let mut ws = advanced_sheet();
    ws.charts = Some(vec![advanced_chart()]);
    sheet.worksheets = vec![ws];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let archive = zip::ZipArchive::new(Cursor::new(bytes.as_slice())).expect("zip");
    let charts = archive
        .file_names()
        .filter(|name| name.starts_with("xl/charts/chart") && name.ends_with(".xml"))
        .count();
    let drawings = archive
        .file_names()
        .filter(|name| name.starts_with("xl/drawings/drawing") && name.ends_with(".xml"))
        .count();
    assert_eq!(charts, 1);
    assert_eq!(drawings, 1);
    let xml = chart_entries(&bytes);
    assert_eq!(xml.matches("<c:ser>").count(), 2);
}

fn flag_chart(options: ChartOptions) -> ChartConfig {
    let mut chart = advanced_chart();
    chart.chart_type = "column".to_string();
    chart.definition = None;
    chart.options = options;
    chart
}

#[test]
fn regenerated_export_preserves_false_show_flags_and_clustered_grouping() {
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4204-flags-off".to_string();
    let mut ws = advanced_sheet();
    ws.charts = Some(vec![flag_chart(ChartOptions {
        show_legend: false,
        show_grid: false,
        stacked: false,
        ..ChartOptions::default()
    })]);
    sheet.worksheets = vec![ws];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let xml = chart_entries(&bytes);
    assert!(!xml.contains("<c:legend"), "hidden legend must not be emitted: {xml}");
    assert!(
        !xml.contains("<c:majorGridlines"),
        "hidden grid must not be emitted: {xml}"
    );
    assert!(xml.contains(r#"<c:grouping val="clustered"/>"#), "{xml}");
    assert!(!xml.contains(r#"<c:grouping val="stacked"/>"#), "{xml}");

    let imported = crate::storage::import_spreadsheet_bytes(&bytes, "off.xlsx", "owner")
        .expect("re-import");
    let chart = &imported.worksheets[0]
        .charts
        .as_ref()
        .expect("charts re-imported")[0];
    assert!(!chart.options.show_legend, "show_legend stays false");
    assert!(!chart.options.show_grid, "show_grid stays false");
    assert!(!chart.options.stacked, "stacked stays false");
    assert!(
        chart.options.extra.get("legend").is_none(),
        "no synthetic legend position on re-import"
    );
    assert_eq!(chart.datasets[0].data, vec![-40.0, 150.0]);
    assert_eq!(chart.datasets[1].data, vec![5.0, 300.0]);
}

#[test]
fn regenerated_export_preserves_true_legend_grid_and_stacked_flags() {
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    sheet.id = "sheet-4204-flags-on".to_string();
    let mut ws = advanced_sheet();
    ws.charts = Some(vec![flag_chart(ChartOptions {
        show_legend: true,
        show_grid: true,
        stacked: true,
        ..ChartOptions::default()
    })]);
    sheet.worksheets = vec![ws];
    let bytes = crate::storage::convert_to_xlsx(&sheet).expect("export");
    let xml = chart_entries(&bytes);
    assert!(xml.contains("<c:legend>"), "visible legend emitted: {xml}");
    assert!(xml.contains("<c:majorGridlines"), "visible grid emitted: {xml}");
    assert!(xml.contains(r#"<c:grouping val="stacked"/>"#), "{xml}");
    assert!(xml.contains(r#"<c:overlap val="100"/>"#), "{xml}");

    let imported = crate::storage::import_spreadsheet_bytes(&bytes, "on.xlsx", "owner")
        .expect("re-import");
    let chart = &imported.worksheets[0]
        .charts
        .as_ref()
        .expect("charts re-imported")[0];
    assert!(chart.options.show_legend, "show_legend stays true");
    assert!(chart.options.show_grid, "show_grid stays true");
    assert!(chart.options.stacked, "stacked stays true");
    assert_eq!(chart.datasets[0].data, vec![-40.0, 150.0]);
}
