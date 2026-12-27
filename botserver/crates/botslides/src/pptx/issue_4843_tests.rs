//! #4843 — insert an editable column chart into an imported PPTX and reopen
//! its data.

use super::chart::chart_part_xml;
use super::chart_workbook::parse_embedded_workbook;
use super::model_slides;
use super::preserve::{preserve_pptx, PreservedPptx};
use super::test_support::{add_part, full_deck, part, raw_entry, source_of, text_box};
use super::{load_pptx, ModelSlide};
use crate::ooxml::package::read_part_bytes;
use crate::types::{
    ChartData, ChartDataset, ElementContent, ElementStyle, SlideElement,
};

fn chart_element(
    title: Option<&str>,
    chart_type: &str,
    labels: &[&str],
    label: &str,
    data: &[f64],
    color: &str,
) -> SlideElement {
    SlideElement {
        id: "chart_inserted".to_string(),
        element_type: "chart".to_string(),
        x: 80.0,
        y: 90.0,
        width: 460.0,
        height: 260.0,
        rotation: 0.0,
        content: ElementContent {
            text: title.map(str::to_string),
            chart_data: Some(ChartData {
                chart_type: chart_type.to_string(),
                labels: labels.iter().map(|value| value.to_string()).collect(),
                datasets: vec![ChartDataset {
                    label: label.to_string(),
                    data: data.to_vec(),
                    color: color.to_string(),
                    series_type: None,
                    axis: None,
                }],
                boundary: None,
            }),
            ..Default::default()
        },
        style: ElementStyle::default(),
        animations: Vec::new(),
        z_index: 0,
        locked: false,
    }
}

fn imported_with_chart() -> (Vec<u8>, Vec<ModelSlide>) {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Quarterly review"], true)],
        &[None],
    );
    let mut presentation = load_pptx(&original).expect("import source deck");
    presentation.slides[0].elements.push(chart_element(
        Some("Sales"),
        "column",
        &["Jan", "Feb", "Mar"],
        "Revenue",
        &[10.0, 20.0, 15.0],
        "#FFA65B",
    ));
    let model = model_slides(&presentation);
    (original, model)
}

fn patched(original: &[u8], model: &[ModelSlide]) -> Vec<u8> {
    match preserve_pptx(original, &source_of(original), model).expect("preserve inserted chart") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "unexpected refusal: {report:?}");
            bytes
        }
        other => panic!("inserting a native chart must patch the package: {other:?}"),
    }
}

fn workbook_cell(bytes: &[u8], cell: &str) -> Option<f64> {
    let part_name = "ppt/embeddings/workbook1.xlsx";
    let workbook = read_part_bytes(bytes, part_name)
        .expect("read embedded workbook")
        .expect("embedded workbook part");
    let parsed = parse_embedded_workbook(part_name.to_string(), workbook)
        .expect("parse embedded workbook");
    parsed
        .parsed
        .get("Sheet1")
        .and_then(|sheet| sheet.cells.get(cell).copied().flatten())
}

#[test]
fn inserted_column_chart_is_a_native_chart_part_and_reopens_editable() {
    let (original, model) = imported_with_chart();
    let bytes = patched(&original, &model);

    let slide = part(&bytes, "ppt/slides/slide1.xml");
    assert!(slide.contains("<a:t>Quarterly review</a:t>"), "source text survives");
    assert!(slide.contains("<p:graphicFrame>"), "chart frame added: {slide}");
    assert!(slide.contains("<p:xfrm>"), "chart frame uses p:xfrm: {slide}");
    assert!(slide.contains("<c:chart"), "chart reference added: {slide}");

    let rels = part(&bytes, "ppt/slides/_rels/slide1.xml.rels");
    assert!(rels.contains("/relationships/chart"), "{rels}");
    assert!(rels.contains("Target=\"../charts/chart1.xml\""), "{rels}");
    let types = part(&bytes, "[Content_Types].xml");
    assert!(types.contains("/ppt/charts/chart1.xml"), "{types}");
    assert!(types.contains("drawingml.chart+xml"), "{types}");
    let chart_xml = part(&bytes, "ppt/charts/chart1.xml");
    assert!(chart_xml.contains("<c:barChart>"), "{chart_xml}");
    assert!(chart_xml.contains("<c:barDir val=\"col\"/>"), "{chart_xml}");
    assert!(chart_xml.contains("<c:v>Jan</c:v>"), "{chart_xml}");
    assert!(chart_xml.contains("<c:v>20</c:v>"), "{chart_xml}");
    assert!(
        chart_xml.contains("<a:t>Sales</a:t>"),
        "chart title written: {chart_xml}"
    );
    assert!(
        chart_xml.contains("<c:externalData r:id=\"rIdWorkbook\">"),
        "chart points at its embedded workbook: {chart_xml}"
    );
    let chart_rels = part(&bytes, "ppt/charts/_rels/chart1.xml.rels");
    assert!(
        chart_rels.contains("../embeddings/workbook1.xlsx"),
        "chart relationship targets the workbook: {chart_rels}"
    );
    assert!(types.contains("/ppt/embeddings/workbook1.xlsx"), "{types}");
    assert!(types.contains("spreadsheetml.sheet"), "{types}");
    assert_eq!(workbook_cell(&bytes, "B2"), Some(10.0));
    assert_eq!(workbook_cell(&bytes, "B3"), Some(20.0));
    assert_eq!(
        raw_entry(&original, "ppt/slideMasters/slideMaster1.xml"),
        raw_entry(&bytes, "ppt/slideMasters/slideMaster1.xml"),
        "unrelated parts keep their bytes"
    );

    let reopened = load_pptx(&bytes).expect("reopen patched deck");
    let element = reopened.slides[0]
        .elements
        .iter()
        .find(|item| item.element_type == "chart")
        .expect("chart reimported");
    assert!((element.x - 80.0).abs() < 0.5, "x restored: {}", element.x);
    assert!((element.y - 90.0).abs() < 0.5, "y restored: {}", element.y);
    assert!((element.width - 460.0).abs() < 0.5, "width restored: {}", element.width);
    assert!((element.height - 260.0).abs() < 0.5, "height restored: {}", element.height);
    let data = element.content.chart_data.as_ref().expect("reopened chart data");
    assert_eq!(data.chart_type, "column");
    assert_eq!(data.labels, vec!["Jan", "Feb", "Mar"]);
    assert_eq!(data.datasets.len(), 1);
    assert_eq!(data.datasets[0].label, "Revenue");
    assert_eq!(data.datasets[0].data, vec![10.0, 20.0, 15.0]);
    assert_eq!(data.datasets[0].color, "#ffa65b");
    assert_eq!(element.content.text.as_deref(), Some("Sales"));
    assert!(!element.locked, "the reopened column chart stays editable");

    let mut edited = model_slides(&reopened);
    edited[0].chart_data[0].datasets[0].data[1] = 35.0;
    if let Some(chart) = edited[0].chart_elements.first_mut() {
        if let Some(chart_data) = chart.data.as_mut() {
            chart_data.datasets[0].data[1] = 35.0;
        }
    }
    let updated = patched(&bytes, &edited);
    let updated_xml = part(&updated, "ppt/charts/chart1.xml");
    assert!(updated_xml.contains("<c:v>35</c:v>"), "{updated_xml}");
    assert!(!updated_xml.contains("<c:v>20</c:v>"), "{updated_xml}");
    assert_eq!(workbook_cell(&updated, "B2"), Some(10.0));
    assert_eq!(workbook_cell(&updated, "B3"), Some(35.0));
    let reopened_again = load_pptx(&updated).expect("reopen edited deck");
    let updated_data = reopened_again.slides[0]
        .elements
        .iter()
        .find_map(|item| item.content.chart_data.as_ref())
        .expect("edited chart data");
    assert_eq!(updated_data.datasets[0].data, vec![10.0, 35.0, 15.0]);

    match preserve_pptx(
        &updated,
        &source_of(&updated),
        &model_slides(&reopened_again),
    )
    .expect("noop save of reopened deck")
    {
        PreservedPptx::Unchanged(same, report) => {
            assert_eq!(same, updated);
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("a reopened saved column chart must be a no-op: {other:?}"),
    }
}

fn existing_chart_deck() -> Vec<u8> {
    let frame = "<p:graphicFrame><p:xfrm><a:off x=\"0\" y=\"0\"/>\
        <a:ext cx=\"2540000\" cy=\"1270000\"/></p:xfrm>\
        <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/chart\">\
        <c:chart r:id=\"rId2\"/></a:graphicData></a:graphic></p:graphicFrame>";
    let body = format!("{}{frame}", text_box(10, 20, 400, 100, &["Existing"], true));
    let deck = full_deck(&[&body], &[None]);
    let rels = "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
        <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart\" Target=\"../charts/chart1.xml\"/>\
        </Relationships>";
    let deck = add_part(&deck, "ppt/slides/_rels/slide1.xml.rels", rels);
    let data = ChartData {
        chart_type: "column".to_string(),
        labels: vec!["Jan".to_string(), "Feb".to_string()],
        datasets: vec![ChartDataset {
            label: "Old".to_string(),
            data: vec![1.0, 2.0],
            color: "#112233".to_string(),
            series_type: None,
            axis: None,
        }],
        boundary: None,
    };
    add_part(
        &deck,
        "ppt/charts/chart1.xml",
        &chart_part_xml(&data, Some("Existing chart")),
    )
}

#[test]
fn added_chart_keeps_an_existing_native_chart_byte_identical() {
    let original = existing_chart_deck();
    let mut presentation = load_pptx(&original).expect("import existing chart deck");
    assert_eq!(
        presentation.slides[0]
            .elements
            .iter()
            .filter(|item| item.element_type == "chart")
            .count(),
        1
    );
    presentation.slides[0].elements.push(chart_element(
        None,
        "column",
        &["Q1", "Q2"],
        "Added",
        &[4.0, 7.0],
        "#445566",
    ));
    let model = model_slides(&presentation);
    let bytes = patched(&original, &model);
    assert_eq!(
        raw_entry(&original, "ppt/charts/chart1.xml"),
        raw_entry(&bytes, "ppt/charts/chart1.xml"),
        "existing chart part is not rewritten"
    );
    let chart2 = part(&bytes, "ppt/charts/chart2.xml");
    assert!(chart2.contains("<c:v>Q1</c:v>"), "{chart2}");
    assert!(chart2.contains("<c:v>7</c:v>"), "{chart2}");
    let rels = part(&bytes, "ppt/slides/_rels/slide1.xml.rels");
    assert!(rels.contains("Target=\"../charts/chart1.xml\""), "{rels}");
    assert!(rels.contains("Target=\"../charts/chart2.xml\""), "{rels}");
    let reopened = load_pptx(&bytes).expect("reopen two-chart deck");
    let charts: Vec<_> = reopened.slides[0]
        .elements
        .iter()
        .filter_map(|item| item.content.chart_data.as_ref())
        .collect();
    assert_eq!(charts.len(), 2);
    assert_eq!(charts[1].datasets[0].data, vec![4.0, 7.0]);
    assert_eq!(charts[1].datasets[0].label, "Added");
}

#[test]
fn added_chart_without_data_is_still_refused_without_writing() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Body"], true)],
        &[None],
    );
    let mut presentation = load_pptx(&original).expect("import source deck");
    presentation.slides[0].elements.push(SlideElement {
        content: ElementContent {
            text: Some("No data".to_string()),
            chart_data: None,
            ..Default::default()
        },
        ..chart_element(None, "column", &["A"], "Series", &[1.0], "#445566")
    });
    let model = model_slides(&presentation);
    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "element_added");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a chart without structured data must refuse: {other:?}"),
    }
}

#[test]
fn inserted_chart_outside_the_column_builder_is_refused_with_a_typed_code() {
    let original = full_deck(
        &[&text_box(10, 20, 400, 100, &["Body"], true)],
        &[None],
    );
    let mut presentation = load_pptx(&original).expect("import source deck");
    presentation.slides[0].elements.push(chart_element(
        None,
        "line",
        &["May", "June"],
        "Units",
        &[3.0, 8.0],
        "#445566",
    ));
    let model = model_slides(&presentation);
    match preserve_pptx(&original, &source_of(&original), &model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "chart_insert_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a non-column chart must refuse: {other:?}"),
    }

    let mut mismatched = load_pptx(&original).expect("import second source deck");
    mismatched.slides[0].elements.push(chart_element(
        None,
        "column",
        &["May", "June"],
        "Units",
        &[3.0],
        "#445566",
    ));
    let mismatched = model_slides(&mismatched);
    match preserve_pptx(&original, &source_of(&original), &mismatched).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.warning_codes(), "chart_insert_unsupported");
            assert_eq!(report.slides_patched, 0);
        }
        other => panic!("a mismatched column chart must refuse: {other:?}"),
    }
}
