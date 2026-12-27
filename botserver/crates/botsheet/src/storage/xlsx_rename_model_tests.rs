//! Model-side rename propagation regression (#4251).

use crate::storage::xlsx_rename_model::rename_worksheet_model;
use crate::types::{
    CellData, CellStyle, ChartConfig, ChartDataset, ChartDefinition, ChartOptions, ChartPosition,
    ChartSeries, ConditionalFormatRule, Hyperlink, PivotSource, PivotSourceStatus, PivotTable,
    ValidationRule, Worksheet,
};
use botsheet_core::engine::value::CellValue;
use std::collections::HashMap;

#[test]
fn model_rename_updates_formulas_ranges_links_charts_and_pivots() {
    let mut sheet = crate::storage::create_new_spreadsheet("owner");
    let mut source = Worksheet {
        name: "Pivot Mensal".to_string(),
        ..Worksheet::default()
    };
    source.data.insert(
        "4,1".to_string(),
        CellData {
            value: Some("10".to_string()),
            typed: Some(CellValue::Number(10.0)),
            ..CellData::default()
        },
    );
    source.pivots = Some(vec![PivotTable {
        name: "Pivot1".to_string(),
        worksheet_index: Some(0),
        worksheet_name: Some("Pivot Mensal".to_string()),
        location: Some("A3:C10".to_string()),
        source: PivotSource {
            cache_id: Some(1),
            sheet: Some("Pivot Mensal".to_string()),
            range: Some("A1:B5".to_string()),
            status: PivotSourceStatus::Ok,
            cache_definition: true,
            cache_records: true,
            grouped: false,
        },
        fields: Vec::new(),
        parts: Vec::new(),
    }]);

    let mut summary = Worksheet {
        name: "Summary".to_string(),
        ..Worksheet::default()
    };
    summary.data.insert(
        "0,0".to_string(),
        CellData {
            value: Some("0".to_string()),
            typed: Some(CellValue::Number(0.0)),
            formula: Some(
                "SUM('Pivot Mensal'!$B$5:$B$28)+\"Pivot Mensal!\"+'[Other.xlsx]Pivot Mensal'!A1+'Pivot Mensal 2'!A1"
                    .to_string(),
            ),
            ..CellData::default()
        },
    );
    let mut validations = HashMap::new();
    validations.insert(
        "A1".to_string(),
        ValidationRule {
            validation_type: "list".to_string(),
            operator: None,
            value1: Some("'Pivot Mensal'!$A$1:$A$5".to_string()),
            value2: None,
            allowed_values: None,
            list_source: Some("'Pivot Mensal'!$A$1:$A$5".to_string()),
            list_expression: Some("'Pivot Mensal'!$A$1:$A$5".to_string()),
            allow_blank: false,
            advisory: false,
            error_title: None,
            error_message: None,
            input_title: None,
            input_message: None,
        },
    );
    summary.validations = Some(validations);
    summary.conditional_formats = Some(vec![ConditionalFormatRule {
        id: "cf1".to_string(),
        start_row: 0,
        start_col: 0,
        end_row: 1,
        end_col: 1,
        rule_type: "expression".to_string(),
        condition: "'Pivot Mensal'!B1>0".to_string(),
        style: CellStyle::default(),
        priority: 1,
        stop_if_true: false,
    }]);
    let mut links = HashMap::new();
    links.insert(
        "0,1".to_string(),
        Hyperlink {
            url: "'Pivot Mensal'!A1".to_string(),
            tooltip: None,
            is_internal: true,
        },
    );
    summary.hyperlinks = Some(links);
    summary.print_areas = Some(vec!["'Pivot Mensal'!$A$1:$B$10".to_string()]);
    summary.charts = Some(vec![ChartConfig {
        id: "chart-1".to_string(),
        chart_type: "bar".to_string(),
        title: "Sales".to_string(),
        data_range: "'Pivot Mensal'!$B$5:$B$28".to_string(),
        label_range: "'Pivot Mensal'!$A$5:$A$28".to_string(),
        position: ChartPosition {
            row: 5,
            col: 1,
            width: 300,
            height: 180,
        },
        options: ChartOptions::default(),
        datasets: vec![ChartDataset {
            label: "Sales".to_string(),
            data: vec![10.0],
            color: "#3b82f6".to_string(),
            background_color: None,
        }],
        labels: vec!["Jan".to_string()],
        definition: Some(ChartDefinition {
            part: "xl/charts/chart1.xml".to_string(),
            drawing_part: None,
            anchor: None,
            position: None,
            raw_type: "barChart".to_string(),
            chart_type: "bar".to_string(),
            title: "Sales".to_string(),
            legend_position: Some("r".to_string()),
            series: vec![ChartSeries {
                name: Some("Sales".to_string()),
                name_ref: Some("'Pivot Mensal'!$B$4".to_string()),
                categories_ref: Some("'Pivot Mensal'!$A$5:$A$28".to_string()),
                values_ref: Some("'Pivot Mensal'!$B$5:$B$28".to_string()),
                categories: vec!["Jan".to_string()],
                values: vec![10.0],
                dangling: false,
            }],
            passthrough: Default::default(),
        }),
    }]);
    sheet.worksheets = vec![source, summary];

    rename_worksheet_model(&mut sheet, 0, "Director's Review");
    assert_eq!(sheet.worksheets[0].name, "Director's Review");
    let renamed = "'Director''s Review'!";
    let summary = &sheet.worksheets[1];
    let formula = summary.data["0,0"].formula.as_deref().expect("formula");
    assert!(formula.contains(&format!("{renamed}$B$5:$B$28")), "{formula}");
    assert!(formula.contains("\"Pivot Mensal!\""), "{formula}");
    assert!(formula.contains("'[Other.xlsx]Pivot Mensal'!A1"), "{formula}");
    assert!(formula.contains("'Pivot Mensal 2'!A1"), "{formula}");
    let rule = &summary.validations.as_ref().expect("validations")["A1"];
    assert_eq!(
        rule.value1.as_deref(),
        Some("'Director''s Review'!$A$1:$A$5")
    );
    assert_eq!(
        rule.list_source.as_deref(),
        Some("'Director''s Review'!$A$1:$A$5")
    );
    assert_eq!(
        rule.list_expression.as_deref(),
        Some("'Director''s Review'!$A$1:$A$5")
    );
    assert_eq!(
        summary.conditional_formats.as_ref().expect("cf")[0].condition,
        "'Director''s Review'!B1>0"
    );
    assert_eq!(
        summary.hyperlinks.as_ref().expect("links")["0,1"].url,
        "'Director''s Review'!A1"
    );
    assert_eq!(
        summary.print_areas.as_ref().expect("print")[0],
        "'Director''s Review'!$A$1:$B$10"
    );
    let chart = &summary.charts.as_ref().expect("charts")[0];
    assert_eq!(chart.data_range, "'Director''s Review'!$B$5:$B$28");
    assert_eq!(chart.label_range, "'Director''s Review'!$A$5:$A$28");
    let series = &chart.definition.as_ref().expect("definition").series[0];
    assert_eq!(
        series.name_ref.as_deref(),
        Some("'Director''s Review'!$B$4")
    );
    let pivot = &sheet.worksheets[0].pivots.as_ref().expect("pivots")[0];
    assert_eq!(pivot.source.sheet.as_deref(), Some("Director's Review"));
    assert_eq!(pivot.worksheet_name.as_deref(), Some("Director's Review"));

    rename_worksheet_model(&mut sheet, 0, "Pivot Mensal");
    assert_eq!(sheet.worksheets[0].name, "Pivot Mensal");
    let summary = &sheet.worksheets[1];
    let formula = summary.data["0,0"].formula.as_deref().expect("formula");
    assert!(formula.contains("'Pivot Mensal'!$B$5:$B$28"), "{formula}");
    assert!(!formula.contains("Director"), "{formula}");
    assert_eq!(
        summary.charts.as_ref().expect("charts")[0].data_range,
        "'Pivot Mensal'!$B$5:$B$28"
    );
}
