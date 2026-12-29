//! #4843 — two-slide fixture: existing chart + inserted column chart.

use super::issue_4842_fixture::{deck, sheet_xml, ChartSpec};
use super::test_support::{part, raw_entry, source_of};
use super::{
    export_pptx_with_original, load_pptx, model_slides, preserve_pptx, ModelSlide, PreservedPptx,
};
use crate::types::{
    ChartData, ChartDataset, ElementContent, ElementStyle, PptxPatchWarning, SlideElement,
};

fn column_element(labels: &[&str], values: &[f64]) -> SlideElement {
    SlideElement {
        id: "chart_new".to_string(),
        element_type: "chart".to_string(),
        x: 80.0,
        y: 90.0,
        width: 460.0,
        height: 260.0,
        rotation: 0.0,
        content: ElementContent {
            text: Some("Units by month".to_string()),
            chart_data: Some(ChartData {
                chart_type: "column".to_string(),
                labels: labels.iter().map(|value| value.to_string()).collect(),
                datasets: vec![ChartDataset {
                    label: "Units".to_string(),
                    data: values.to_vec(),
                    color: "#FFA65B".to_string(),
                    series_type: Some("column".to_string()),
                    axis: Some("primary".to_string()),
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

fn two_slide_source() -> Vec<u8> {
    let sheet = sheet_xml("10", "20", "100", "200");
    deck(
        &[
            vec![ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0])],
            Vec::new(),
        ],
        &sheet,
        true,
    )
}

fn patched(original: &[u8], model: &[ModelSlide]) -> Vec<u8> {
    match preserve_pptx(original, &source_of(original), model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "unexpected refusal: {report:?}");
            bytes
        }
        other => panic!("expected patched package, got {other:?}"),
    }
}

fn refused(original: &[u8], model: &[ModelSlide]) -> String {
    match preserve_pptx(original, &source_of(original), model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.slides_patched, 0);
            report.warning_codes()
        }
        other => panic!("expected refusal, got {other:?}"),
    }
}

fn model_with_column(original: &[u8], element: SlideElement) -> Vec<ModelSlide> {
    let mut presentation = load_pptx(original).expect("import source deck");
    presentation.slides[1].elements.push(element);
    model_slides(&presentation)
}

#[test]
fn two_slide_deck_keeps_existing_chart_and_adds_editable_column_chart() {
    let original = two_slide_source();
    let model = model_with_column(&original, column_element(&["May", "June"], &[3.0, 8.0]));
    let bytes = patched(&original, &model);

    assert_eq!(
        raw_entry(&original, "ppt/charts/chart1.xml"),
        raw_entry(&bytes, "ppt/charts/chart1.xml"),
        "the source chart on slide 1 stays byte-identical"
    );
    assert_eq!(
        raw_entry(&original, "ppt/embeddings/workbook1.xlsx"),
        raw_entry(&bytes, "ppt/embeddings/workbook1.xlsx"),
        "the source embedded workbook stays byte-identical"
    );
    let slide2 = part(&bytes, "ppt/slides/slide2.xml");
    assert!(slide2.contains("<p:graphicFrame>"), "{slide2}");
    assert!(slide2.contains("<c:chart"), "{slide2}");
    let rels2 = part(&bytes, "ppt/slides/_rels/slide2.xml.rels");
    assert!(rels2.contains("Target=\"../charts/chart2.xml\""), "{rels2}");
    let chart2 = part(&bytes, "ppt/charts/chart2.xml");
    assert!(chart2.contains("<c:barDir val=\"col\"/>"), "{chart2}");
    assert!(chart2.contains("<c:f>Sheet1!$A$2:$A$3</c:f>"), "{chart2}");
    assert!(chart2.contains("<c:f>Sheet1!$B$2:$B$3</c:f>"), "{chart2}");
    assert!(chart2.contains("<c:v>May</c:v>"), "{chart2}");
    assert!(chart2.contains("<c:v>8</c:v>"), "{chart2}");
    assert!(
        chart2.contains("<c:externalData r:id=\"rIdWorkbook\"><c:autoUpdate val=\"0\"/>"),
        "{chart2}"
    );
    let chart2_rels = part(&bytes, "ppt/charts/_rels/chart2.xml.rels");
    assert!(
        chart2_rels.contains("Target=\"../embeddings/workbook2.xlsx\""),
        "{chart2_rels}"
    );
    let workbook2 = super::chart_workbook::parse_embedded_workbook(
        "ppt/embeddings/workbook2.xlsx".to_string(),
        crate::ooxml::package::read_part_bytes(&bytes, "ppt/embeddings/workbook2.xlsx")
            .expect("read workbook2")
            .expect("workbook2 present"),
    )
    .expect("parse embedded workbook2");
    let sheet = workbook2.parsed.get("Sheet1").expect("Sheet1");
    assert_eq!(sheet.cells.get("B2").copied().flatten(), Some(3.0));
    assert_eq!(sheet.cells.get("B3").copied().flatten(), Some(8.0));
    assert!(sheet.cells.contains_key("A2") && sheet.cells.contains_key("A3"));

    let reopened = load_pptx(&bytes).expect("reopen patched deck");
    assert_eq!(
        reopened
            .slides
            .iter()
            .flat_map(|slide| slide.elements.iter())
            .filter(|item| item.element_type == "chart")
            .count(),
        2,
        "both slides carry a native chart frame"
    );
    let inserted = reopened.slides[1]
        .elements
        .iter()
        .find_map(|item| item.content.chart_data.as_ref())
        .expect("slide 2 chart data");
    assert_eq!(inserted.chart_type, "column");
    assert_eq!(inserted.labels, vec!["May", "June"]);
    assert_eq!(inserted.datasets[0].label, "Units");
    assert_eq!(inserted.datasets[0].data, vec![3.0, 8.0]);
}

#[test]
fn changing_june_to_nine_saves_twice_with_one_new_chart_and_atomic_workbook() {
    let original = two_slide_source();
    let model = model_with_column(&original, column_element(&["May", "June"], &[3.0, 8.0]));
    let first = patched(&original, &model);

    let mut reopened = load_pptx(&first).expect("reopen");
    let slide_chart = reopened.slides[1]
        .elements
        .iter_mut()
        .find(|item| item.element_type == "chart")
        .expect("inserted chart");
    let data = slide_chart.content.chart_data.as_mut().expect("chart_data");
    data.datasets[0].data[1] = 9.0;
    let updated_model = model_slides(&reopened);
    let second = patched(&first, &updated_model);

    let chart2 = part(&second, "ppt/charts/chart2.xml");
    assert!(chart2.contains("<c:v>9</c:v>"), "{chart2}");
    assert!(!chart2.contains("<c:v>8</c:v>"), "{chart2}");
    assert_eq!(
        raw_entry(&first, "ppt/charts/chart1.xml"),
        raw_entry(&second, "ppt/charts/chart1.xml")
    );
    assert_eq!(
        raw_entry(&first, "ppt/embeddings/workbook1.xlsx"),
        raw_entry(&second, "ppt/embeddings/workbook1.xlsx")
    );
    let workbook2 = super::chart_workbook::parse_embedded_workbook(
        "ppt/embeddings/workbook2.xlsx".to_string(),
        crate::ooxml::package::read_part_bytes(&second, "ppt/embeddings/workbook2.xlsx")
            .expect("read workbook2")
            .expect("workbook2 present"),
    )
    .expect("parse embedded workbook2");
    assert_eq!(
        workbook2.parsed["Sheet1"].cells.get("B3").copied().flatten(),
        Some(9.0)
    );

    // Saving the same edited deck again is a byte-identical no-op: still one
    // inserted chart, not a second chart part or workbook.
    let reopened_again = load_pptx(&second).expect("reopen second save");
    let unchanged_model = model_slides(&reopened_again);
    match preserve_pptx(&second, &source_of(&second), &unchanged_model).expect("preserve") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, second);
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("second save of the same chart edit must be a no-op: {other:?}"),
    }
    let names: Vec<String> = crate::ooxml::package::part_names(&second)
        .expect("parts")
        .into_iter()
        .collect();
    assert_eq!(
        names.iter().filter(|name| name.as_str() == "ppt/charts/chart2.xml").count(),
        1,
        "{names:?}"
    );
    assert_eq!(
        names.iter().filter(|name| name.as_str() == "ppt/embeddings/workbook2.xlsx").count(),
        1
    );
}

#[test]
fn unsupported_family_and_mismatched_lengths_refuse_without_writing() {
    let original = two_slide_source();
    let mut model = model_with_column(&original, column_element(&["May", "June"], &[3.0, 8.0]));
    let chart = model[1].chart_elements.last_mut().expect("inserted chart");
    if let Some(data) = chart.data.as_mut() {
        data.chart_type = "bar".to_string();
    }
    assert_eq!(refused(&original, &model), "chart_insert_unsupported");

    let mut mismatch = model_with_column(&original, column_element(&["May", "June"], &[3.0, 8.0]));
    let chart = mismatch[1].chart_elements.last_mut().expect("inserted chart");
    if let Some(data) = chart.data.as_mut() {
        data.datasets[0].data.truncate(1);
    }
    assert_eq!(refused(&original, &mismatch), "chart_insert_unsupported");
}

#[test]
fn full_export_preserves_imported_deck_and_writes_both_native_charts() {
    let original = two_slide_source();
    let mut presentation = load_pptx(&original).expect("import source deck");
    presentation.slides[1]
        .elements
        .push(column_element(&["May", "June"], &[3.0, 8.0]));

    let exported =
        export_pptx_with_original(&presentation, Some(&original)).expect("full export");
    assert_eq!(exported.fidelity, "preserved");
    assert!(exported.reason.is_none(), "unexpected reason: {:?}", exported.reason);
    assert!(!exported.refused, "valid inserted chart must not refuse");
    assert!(exported.in_place);
    assert!(
        exported.patch.warnings.is_empty(),
        "unexpected refusal: {:?}",
        exported.patch.warnings
    );
    let bytes = exported.bytes;
    assert_eq!(
        raw_entry(&original, "ppt/charts/chart1.xml"),
        raw_entry(&bytes, "ppt/charts/chart1.xml"),
        "the source chart on slide 1 stays byte-identical"
    );
    let chart2 = part(&bytes, "ppt/charts/chart2.xml");
    assert!(chart2.contains("<c:f>Sheet1!$A$2:$A$3</c:f>"), "{chart2}");
    assert!(chart2.contains("<c:f>Sheet1!$B$2:$B$3</c:f>"), "{chart2}");
    assert!(chart2.contains("<c:v>May</c:v>"), "{chart2}");
    assert!(chart2.contains("<c:v>8</c:v>"), "{chart2}");
    let rels2 = part(&bytes, "ppt/slides/_rels/slide2.xml.rels");
    assert!(rels2.contains("Target=\"../charts/chart2.xml\""), "{rels2}");
    let reopened = load_pptx(&bytes).expect("reopen exported deck");
    let charts: Vec<_> = reopened
        .slides
        .iter()
        .flat_map(|slide| slide.elements.iter())
        .filter_map(|item| item.content.chart_data.as_ref())
        .collect();
    assert_eq!(charts.len(), 2, "both slides keep a native editable chart");
    assert_eq!(charts[1].datasets[0].data, vec![3.0, 8.0]);

    let mut edited = load_pptx(&bytes).expect("reopen for edit");
    let inserted = edited.slides[1]
        .elements
        .iter_mut()
        .find(|item| item.element_type == "chart")
        .expect("inserted chart");
    inserted.content.chart_data.as_mut().expect("chart data").datasets[0].data[1] = 9.0;
    let second =
        export_pptx_with_original(&edited, Some(&bytes)).expect("full export after edit");
    assert_eq!(second.fidelity, "preserved");
    assert!(second.reason.is_none(), "unexpected reason: {:?}", second.reason);
    assert!(!second.refused);
    let chart2_edited = part(&second.bytes, "ppt/charts/chart2.xml");
    assert!(chart2_edited.contains("<c:v>9</c:v>"), "{chart2_edited}");
    assert!(!chart2_edited.contains("<c:v>8</c:v>"), "{chart2_edited}");
    let workbook2 = super::chart_workbook::parse_embedded_workbook(
        "ppt/embeddings/workbook2.xlsx".to_string(),
        crate::ooxml::package::read_part_bytes(&second.bytes, "ppt/embeddings/workbook2.xlsx")
            .expect("read workbook2")
            .expect("workbook2 present"),
    )
    .expect("parse embedded workbook2");
    assert_eq!(
        workbook2.parsed["Sheet1"].cells.get("B3").copied().flatten(),
        Some(9.0)
    );
    assert_eq!(
        raw_entry(&bytes, "ppt/charts/chart1.xml"),
        raw_entry(&second.bytes, "ppt/charts/chart1.xml")
    );
}

#[test]
fn full_export_surfaces_native_column_builder_diagnostics() {
    for (mutate, expected) in [
        (
            (|data: &mut ChartData| data.chart_type = "bar".to_string())
                as fn(&mut ChartData),
            "unsupported-chart-family",
        ),
        (
            (|data: &mut ChartData| data.datasets[0].data.truncate(1)) as fn(&mut ChartData),
            "mismatched-series-length",
        ),
    ] {
        let original = two_slide_source();
        let mut presentation = load_pptx(&original).expect("import source deck");
        let mut element = column_element(&["May", "June"], &[3.0, 8.0]);
        mutate(element.content.chart_data.as_mut().expect("chart data"));
        presentation.slides[1].elements.push(element);

        let exported =
            export_pptx_with_original(&presentation, Some(&original)).expect("refusal result");
        assert!(exported.refused, "{expected}: export must refuse");
        assert_eq!(exported.reason, Some("patch_refused"), "{expected}");
        assert_eq!(exported.patch.warning_codes(), "chart_insert_unsupported");
        match &exported.patch.warnings[0] {
            PptxPatchWarning::ChartInsertUnsupported { slide, detail } => {
                assert_eq!(*slide, 1);
                assert!(detail.contains(expected), "{expected}: {detail}");
            }
            other => panic!("unexpected warning: {other:?}"),
        }
        let serialized = serde_json::to_value(&exported.patch.warnings).expect("warning JSON");
        assert!(
            serialized[0]["detail"]
                .as_str()
                .is_some_and(|detail| detail.contains(expected)),
            "{expected}: {serialized}"
        );
    }
}
