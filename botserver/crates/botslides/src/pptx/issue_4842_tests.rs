//! #4842 — atomic chart cache + embedded workbook save regressions.

use super::issue_4842_fixture::{
    deck, sheet_xml, ChartLink, ChartSpec, UNKNOWN_CHART_PART, UNKNOWN_WORKBOOK_PART,
    WORKBOOK_PART,
};
use super::test_support::{raw_entry, source_of};
use super::{load_pptx, model_slides, preserve_pptx, ModelSlide, PreservedPptx};
use crate::ooxml::package::read_part_bytes;

fn model_of(original: &[u8]) -> Vec<ModelSlide> {
    let imported = load_pptx(original).expect("import fixture");
    model_slides(&imported)
}

fn patched(original: &[u8], model: &[ModelSlide]) -> Vec<u8> {
    let source = source_of(original);
    match preserve_pptx(original, &source, model).expect("preserve") {
        PreservedPptx::Patched(bytes, report) => {
            assert!(report.warnings.is_empty(), "unexpected refusal: {report:?}");
            bytes
        }
        other => panic!("expected patched package, got {other:?}"),
    }
}

fn refused(original: &[u8], model: &[ModelSlide]) -> String {
    let source = source_of(original);
    match preserve_pptx(original, &source, model).expect("preserve") {
        PreservedPptx::Refused(report) => {
            assert_eq!(report.slides_patched, 0);
            report.warning_codes()
        }
        other => panic!("expected refusal, got {other:?}"),
    }
}

fn sheet_text(bytes: &[u8], part: &str) -> String {
    String::from_utf8(
        read_part_bytes(bytes, part)
            .expect("read part")
            .expect("part present"),
    )
    .expect("utf-8")
}

#[test]
fn linked_numeric_edit_updates_chart_cache_and_workbook_cell_atomically() {
    let sheet = sheet_xml("10", "20", "100", "200");
    let original = deck(
        &[vec![ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0])]],
        &sheet,
        true,
    );
    let imported = load_pptx(&original).expect("import fixture");
    let chart = imported.slides[0]
        .elements
        .iter()
        .find_map(|element| element.content.chart_data.as_ref())
        .expect("chart data");
    assert_eq!(chart.datasets[0].data, vec![10.0, 20.0]);

    let mut model = model_slides(&imported);
    model[0].chart_data[0].datasets[0].data[1] = 35.0;
    let patched = patched(&original, &model);

    let chart_xml = sheet_text(&patched, "ppt/charts/chart1.xml");
    assert!(chart_xml.contains("<c:v>10</c:v>"), "{chart_xml}");
    assert!(chart_xml.contains("<c:v>35</c:v>"), "{chart_xml}");
    assert!(!chart_xml.contains("<c:v>20</c:v>"), "{chart_xml}");

    let embedded = read_part_bytes(&patched, WORKBOOK_PART)
        .expect("read workbook")
        .expect("workbook present");
    let sheet = sheet_text(&embedded, "xl/worksheets/sheet1.xml");
    assert!(
        sheet.contains("<c r=\"B3\" s=\"1\"><v>35</v></c>"),
        "workbook cell updated: {sheet}"
    );
    assert!(sheet.contains("<c r=\"B2\" s=\"1\"><v>10</v></c>"), "{sheet}");
    assert!(sheet.contains("<c r=\"C3\" s=\"1\"><v>200</v></c>"), "{sheet}");
    assert!(
        sheet.contains("<c r=\"D4\" s=\"1\"><f>SUM(B2:B3)</f><v>30</v></c>"),
        "unrelated formula cell untouched: {sheet}"
    );

    // Unknown relationships and sentinel parts survive byte for byte.
    for part in [
        "ppt/charts/_rels/chart1.xml.rels",
        UNKNOWN_CHART_PART,
    ] {
        assert_eq!(
            raw_entry(&original, part),
            raw_entry(&patched, part),
            "{part} must survive"
        );
    }
    let workbook_rel = "xl/_rels/workbook.xml.rels";
    let original_workbook = read_part_bytes(&original, WORKBOOK_PART)
        .expect("read original workbook")
        .expect("original workbook");
    assert_eq!(
        read_part_bytes(&original_workbook, workbook_rel).expect("read original rels"),
        read_part_bytes(&embedded, workbook_rel).expect("read patched rels"),
        "workbook unknown relationships preserved"
    );
    assert_eq!(
        read_part_bytes(&original_workbook, UNKNOWN_WORKBOOK_PART)
            .expect("read original unknown part"),
        read_part_bytes(&embedded, UNKNOWN_WORKBOOK_PART).expect("read patched unknown part"),
        "unknown workbook part preserved"
    );
    let reopened = load_pptx(&patched).expect("reopen patched deck");
    let reopened_chart = reopened.slides[0]
        .elements
        .iter()
        .find_map(|element| element.content.chart_data.as_ref())
        .expect("reopened chart");
    assert_eq!(reopened_chart.datasets[0].data, vec![10.0, 35.0]);
    let reopened_model = model_slides(&reopened);
    match preserve_pptx(&patched, &source_of(&patched), &reopened_model).expect("noop reopen") {
        PreservedPptx::Unchanged(bytes, report) => {
            assert_eq!(bytes, patched);
            assert!(report.warnings.is_empty(), "{report:?}");
        }
        other => panic!("a reopened saved deck must be a no-op: {other:?}"),
    }
}

#[test]
fn unsupported_binding_refuses_chart_edit_but_unrelated_title_edit_keeps_cache() {
    let sheet = sheet_xml("10", "20", "100", "200");
    let original = deck(
        &[vec![ChartSpec::linked("Data!NamedRange", [10.0, 20.0])]],
        &sheet,
        true,
    );
    let mut model = model_of(&original);
    model[0].chart_data[0].datasets[0].data[1] = 35.0;
    assert_eq!(refused(&original, &model), "chart_binding_unsupported");

    let mut titled = model_of(&original);
    titled[0].shapes[0].paragraphs = vec!["Edited title".to_string()];
    let patched = patched(&original, &titled);
    assert_eq!(raw_entry(&original, "ppt/charts/chart1.xml"), raw_entry(&patched, "ppt/charts/chart1.xml"));
    assert_eq!(raw_entry(&original, WORKBOOK_PART), raw_entry(&patched, WORKBOOK_PART));
    assert!(sheet_text(&patched, "ppt/slides/slide1.xml").contains("<a:t>Edited title</a:t>"));
}

#[test]
fn missing_embedded_workbook_part_refuses_chart_edit() {
    let sheet = sheet_xml("10", "20", "100", "200");
    let original = deck(
        &[vec![ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0])]],
        &sheet,
        false,
    );
    let mut model = model_of(&original);
    model[0].chart_data[0].datasets[0].data[1] = 35.0;
    assert_eq!(refused(&original, &model), "chart_workbook_missing");
}

#[test]
fn conflicting_shared_cell_refuses_and_different_cells_both_survive() {
    let sheet = sheet_xml("10", "20", "100", "200");
    let conflict_sheet = deck(
        &[
            vec![
                ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0]),
                ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0]),
            ],
        ],
        &sheet,
        true,
    );
    let mut shared = model_of(&conflict_sheet);
    shared[0].chart_data[0].datasets[0].data[1] = 35.0;
    shared[0].chart_data[1].datasets[0].data[1] = 40.0;
    assert_eq!(refused(&conflict_sheet, &shared), "chart_binding_conflict");

    let original = deck(
        &[
            vec![
                ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0]),
                ChartSpec::linked("Data!$C$2:$C$3", [100.0, 200.0]),
            ],
        ],
        &sheet,
        true,
    );
    let mut both = model_of(&original);
    both[0].chart_data[0].datasets[0].data[1] = 35.0;
    both[0].chart_data[1].datasets[0].data[1] = 250.0;
    let patched = patched(&original, &both);
    assert!(sheet_text(&patched, "ppt/charts/chart1.xml").contains("<c:v>35</c:v>"));
    assert!(sheet_text(&patched, "ppt/charts/chart2.xml").contains("<c:v>250</c:v>"));
    let embedded = read_part_bytes(&patched, WORKBOOK_PART)
        .expect("read workbook")
        .expect("workbook present");
    let updated = sheet_text(&embedded, "xl/worksheets/sheet1.xml");
    assert!(updated.contains("<c r=\"B3\" s=\"1\"><v>35</v></c>"), "{updated}");
    assert!(updated.contains("<c r=\"C3\" s=\"1\"><v>250</v></c>"), "{updated}");
}

#[test]
fn workbook_already_holding_requested_value_is_a_verified_noop() {
    let sheet = sheet_xml("10", "35", "100", "200");
    let original = deck(
        &[vec![ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0])]],
        &sheet,
        true,
    );
    let mut model = model_of(&original);
    model[0].chart_data[0].datasets[0].data[1] = 35.0;
    let patched = patched(&original, &model);
    assert!(sheet_text(&patched, "ppt/charts/chart1.xml").contains("<c:v>35</c:v>"));
    assert_eq!(
        raw_entry(&original, WORKBOOK_PART),
        raw_entry(&patched, WORKBOOK_PART),
        "already-correct workbook does not need a rewrite"
    );
}

#[test]
fn workbook_value_mismatch_refuses_without_publishing_chart_cache() {
    let sheet = sheet_xml("10", "99", "100", "200");
    let original = deck(
        &[vec![ChartSpec::linked("Data!$B$2:$B$3", [10.0, 20.0])]],
        &sheet,
        true,
    );
    let mut model = model_of(&original);
    model[0].chart_data[0].datasets[0].data[1] = 35.0;
    assert_eq!(refused(&original, &model), "chart_cell_mismatch");
}

#[test]
fn cache_only_and_external_linked_charts_patch_only_their_cache() {
    let sheet = sheet_xml("10", "20", "100", "200");
    for link in [ChartLink::CacheOnly, ChartLink::External] {
        let original = deck(
            &[vec![ChartSpec {
                formula: "Data!$B$2:$B$3".to_string(),
                values: [10.0, 20.0],
                link,
            }]],
            &sheet,
            false,
        );
        let mut model = model_of(&original);
        model[0].chart_data[0].datasets[0].data[1] = 35.0;
        let patched = patched(&original, &model);
        assert!(sheet_text(&patched, "ppt/charts/chart1.xml").contains("<c:v>35</c:v>"));
        assert!(read_part_bytes(&patched, WORKBOOK_PART).expect("read").is_none());
        assert_eq!(
            raw_entry(&original, "ppt/charts/_rels/chart1.xml.rels"),
            raw_entry(&patched, "ppt/charts/_rels/chart1.xml.rels")
        );
    }
}
