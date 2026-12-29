//! Tests for chart extraction from an xlsx package.
//!
//! Split out of `chart_read.rs` to keep that file inside the project size
//! limit; the parser itself stays beside its callers.

use super::*;

/// Builds a workbook carrying a bar chart, the same way a spreadsheet tool
/// writes one: categories on the header row, values underneath, and a
/// drawing part that points at the chart. Generating the package here keeps
/// the test self-contained instead of depending on a file left in `/tmp`.
fn workbook_with_chart() -> Vec<u8> {
    let mut workbook = rust_xlsxwriter::Workbook::new();
    let worksheet = workbook.add_worksheet();
    worksheet.set_name("Planilha1").expect("set sheet name");
    worksheet.write(0, 0, "Mês").expect("write header");
    for (column, label) in ["Jan", "Fev", "Mar", "Abr"].iter().enumerate() {
        worksheet
            .write(0, column as u16 + 1, *label)
            .expect("write category");
    }
    worksheet.write(1, 0, "Vendas").expect("write series name");
    for (column, value) in [110.0, 150.0, 130.0, 170.0].iter().enumerate() {
        worksheet
            .write(1, column as u16 + 1, *value)
            .expect("write value");
    }

    let mut chart = rust_xlsxwriter::Chart::new(rust_xlsxwriter::ChartType::Bar);
    chart.title().set_name("Vendas por Mês");
    // Row 1 holds the categories, row 2 the values they label.
    chart
        .add_series()
        .set_categories("=Planilha1!$B$1:$E$1")
        .set_values("=Planilha1!$B$2:$E$2");
    worksheet.insert_chart(6, 1, &chart).expect("insert chart");

    workbook.save_to_buffer().expect("save workbook")
}

#[test]
fn extracts_chart_from_workbook_package() {
    let bytes = workbook_with_chart();

    let workbook = umya_spreadsheet::reader::xlsx::read_reader(std::io::Cursor::new(&bytes), true)
        .expect("parse");
    let mut worksheets = Vec::new();
    for sheet in workbook.sheet_collection() {
        let mut data = HashMap::new();
        let (max_col, max_row) = sheet.highest_column_and_row();
        for row in 1..=max_row {
            for col in 1..=max_col {
                if let Some(cell) = sheet.cell((col, row)) {
                    let value = cell.value().to_string();
                    if !value.is_empty() {
                        data.insert(
                            format!("{},{}", row - 1, col - 1),
                            crate::types::CellData {
                                value: Some(value),
                                typed: None,
                                formula: None,
                                style: None,
                                format: None,
                                note: None,
                                locked: None,
                                has_comment: None,
                                array_formula_id: None,
                            },
                        );
                    }
                }
            }
        }
        worksheets.push(Worksheet {
            name: sheet.name().to_string(),
            data,
            ..Worksheet::default()
        });
    }
    let charts = extract_charts(&bytes, &worksheets).expect("extract");
    assert!(!charts.is_empty(), "no charts extracted at all");
    let ws0 = &charts[0];
    assert!(!ws0.is_empty(), "worksheet 0 has no charts");
    let c = &ws0[0];
    assert_eq!(c.chart_type, "bar");
    assert_eq!(c.title, "Vendas por Mês");
    assert_eq!(c.labels, vec!["Jan", "Fev", "Mar", "Abr"]);
    assert_eq!(c.datasets.len(), 1);
    assert_eq!(c.datasets[0].data, vec![110.0, 150.0, 130.0, 170.0]);
}

#[test]
fn parses_scatter_x_and_y_series_references() {
    let xml = br#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
<c:chart><c:plotArea><c:scatterChart><c:ser>
<c:tx><c:strRef><c:f>Plan1!$B$1</c:f></c:strRef></c:tx>
<c:xVal><c:numRef><c:f>Plan1!$A$2:$A$3</c:f></c:numRef></c:xVal>
<c:yVal><c:numRef><c:f>Plan1!$B$2:$B$3</c:f></c:numRef></c:yVal>
</c:ser></c:scatterChart></c:plotArea></c:chart></c:chartSpace>"#;
    let parsed = parse_chart(xml);
    assert_eq!(parsed.raw_type, "scatterChart");
    assert_eq!(parsed.series.len(), 1);
    assert_eq!(parsed.series[0].name_ref, "Plan1!$B$1");
    assert_eq!(parsed.series[0].cat_ref, "Plan1!$A$2:$A$3");
    assert_eq!(parsed.series[0].val_ref, "Plan1!$B$2:$B$3");
}

const COMBO_BAR_FIRST: &str =
    r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea>
<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>
<c:ser><c:tx><c:v>Sales</c:v></c:tx><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser>
<c:axId val="1"/><c:axId val="2"/></c:barChart>
<c:lineChart><c:grouping val="standard"/>
<c:ser><c:tx><c:v>Cost</c:v></c:tx><c:val><c:numRef><c:f>Sheet1!$C$2:$C$3</c:f></c:numRef></c:val></c:ser>
<c:axId val="3"/><c:axId val="4"/></c:lineChart>
<c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx>
<c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>
<c:valAx><c:axId val="4"/><c:axPos val="r"/></c:valAx>
</c:plotArea></c:chart></c:chartSpace>"#;

const COMBO_LINE_FIRST: &str =
    r#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart"><c:chart><c:plotArea>
<c:lineChart><c:grouping val="standard"/>
<c:ser><c:tx><c:v>Cost</c:v></c:tx><c:val><c:numRef><c:f>Sheet1!$C$2:$C$3</c:f></c:numRef></c:val></c:ser>
<c:axId val="3"/><c:axId val="4"/></c:lineChart>
<c:barChart><c:barDir val="col"/><c:grouping val="clustered"/>
<c:ser><c:tx><c:v>Sales</c:v></c:tx><c:val><c:numRef><c:f>Sheet1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser>
<c:axId val="1"/><c:axId val="2"/></c:barChart>
<c:catAx><c:axId val="1"/><c:axPos val="b"/></c:catAx>
<c:valAx><c:axId val="2"/><c:axPos val="l"/></c:valAx>
<c:valAx><c:axId val="4"/><c:axPos val="r"/></c:valAx>
</c:plotArea></c:chart></c:chartSpace>"#;

#[test]
fn combo_chart_keeps_bar_grouping_and_clustered_column_family() {
    let parsed = parse_chart(COMBO_BAR_FIRST.as_bytes());
    assert_eq!(parsed.raw_type, "barChart");
    assert_eq!(parsed.chart_type, "clustered-column");
    assert_eq!(parsed.bar_dir.as_deref(), Some("col"));
    assert_eq!(parsed.grouping.as_deref(), Some("clustered"));
    assert_eq!(parsed.series.len(), 2);
    assert_eq!(parsed.series[0].series_type, "column");
    assert_eq!(parsed.series[1].series_type, "line");
    assert!(!parsed.series[0].secondary_axis);
    assert!(parsed.series[1].secondary_axis);

    let reversed = parse_chart(COMBO_LINE_FIRST.as_bytes());
    assert_eq!(reversed.raw_type, "barChart");
    assert_eq!(reversed.chart_type, "clustered-column");
    assert_eq!(reversed.grouping.as_deref(), Some("clustered"));
    assert_eq!(reversed.series[0].series_type, "line");
    assert_eq!(reversed.series[1].series_type, "column");
    assert!(reversed.series[0].secondary_axis);
    assert!(!reversed.series[1].secondary_axis);

    let no_bar_grouping = COMBO_BAR_FIRST.replace(r#"<c:grouping val="clustered"/>"#, "");
    let implicit = parse_chart(no_bar_grouping.as_bytes());
    assert_eq!(implicit.chart_type, "clustered-column");
    assert_eq!(implicit.grouping, None, "line grouping must not classify the bar chart");

    let stacked_xml = COMBO_BAR_FIRST.replace(r#"<c:grouping val="clustered"/>"#,
        r#"<c:grouping val="stacked"/>"#);
    let stacked = parse_chart(stacked_xml.as_bytes());
    assert_eq!(stacked.chart_type, "stacked-column");
    assert_eq!(stacked.grouping.as_deref(), Some("stacked"));
}

#[test]
fn line_chart_keeps_its_own_grouping_without_a_bar_group() {
    let xml = br#"<c:chartSpace xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart">
<c:chart><c:plotArea><c:lineChart><c:grouping val="stacked"/>
<c:ser><c:val><c:numRef><c:f>Plan1!$B$2:$B$3</c:f></c:numRef></c:val></c:ser>
</c:lineChart></c:plotArea></c:chart></c:chartSpace>"#;
    let parsed = parse_chart(xml);
    assert_eq!(parsed.raw_type, "lineChart");
    assert_eq!(parsed.chart_type, "line");
    assert_eq!(parsed.grouping.as_deref(), Some("stacked"));
    assert_eq!(parsed.series[0].series_type, "line");
}
