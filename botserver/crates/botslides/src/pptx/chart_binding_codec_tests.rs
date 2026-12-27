//! #4842 — codec and text-protocol parity tests shared with the browser worker.

use std::collections::BTreeMap;

use super::{
    decode_chart_binding_request, encode_chart_binding_outcome, encode_chart_binding_request,
    plan_chart_binding_updates_text,
};
use crate::pptx::chart_binding::{
    plan_chart_binding_updates, ChartBindingChart, ChartBindingSeries, ChartBindingWorkbook,
};

fn request(desired: [f64; 2], formula: &str) -> (Vec<ChartBindingChart>, BTreeMap<String, ChartBindingWorkbook>) {
    let charts = vec![ChartBindingChart {
        chart_id: "ppt/charts/chart1.xml".to_string(),
        workbook_part: Some("ppt/embeddings/book.xlsx".to_string()),
        series: vec![ChartBindingSeries {
            series_index: 0,
            point_ids: vec![0, 1],
            cached_values: vec![10.0, 20.0],
            desired_values: desired.to_vec(),
            formula: Some(formula.to_string()),
        }],
    }];
    let mut sheet = BTreeMap::new();
    sheet.insert("B2".to_string(), Some(10.0));
    sheet.insert("B3".to_string(), Some(20.0));
    sheet.insert("B4".to_string(), None);
    let mut sheets = BTreeMap::new();
    sheets.insert("Data".to_string(), sheet);
    let mut workbooks = BTreeMap::new();
    workbooks.insert(
        "ppt/embeddings/book.xlsx".to_string(),
        ChartBindingWorkbook { sheets },
    );
    (charts, workbooks)
}

#[test]
fn request_codec_round_trips_escaped_text_and_present_non_numeric_cells() {
    let (mut charts, mut workbooks) = request([10.0, 35.0], "'Bob''s\tSheet'!$B$2:$B$3");
    charts[0].series[0].formula = Some("'Bob''s%Sheet'!$B$2:$B$3".to_string());
    let encoded = encode_chart_binding_request(&charts, &workbooks);
    let (decoded_charts, decoded_workbooks) =
        decode_chart_binding_request(&encoded).expect("decode request");
    assert_eq!(decoded_charts, charts);
    assert_eq!(decoded_workbooks, workbooks);
    assert_eq!(
        decoded_workbooks["ppt/embeddings/book.xlsx"].sheets["Data"]["B4"],
        None
    );
    workbooks.clear();
    assert!(!encoded.is_empty());
}

#[test]
fn text_protocol_matches_typed_planner_for_edits_noops_and_refusals() {
    for (desired, formula, expected_prefix) in [
        ([10.0, 35.0], "Data!$B$2:$B$3", "staged\n"),
        ([10.0, 20.0], "Data!$B$2:$B$3", "unchanged\n"),
        ([10.0, 35.0], "Data!NamedRange", "unsupported\tunsupported_binding\t"),
        ([10.0, 35.0], "Data!$B$2:$B$4", "unsupported\tmissing_destination\t"),
    ] {
        let (charts, workbooks) = request(desired, formula);
        let encoded = encode_chart_binding_request(&charts, &workbooks);
        let expected = encode_chart_binding_outcome(&plan_chart_binding_updates(&charts, &workbooks));
        let actual = plan_chart_binding_updates_text(&encoded);
        assert_eq!(actual, expected, "input {formula}");
        assert!(actual.starts_with(expected_prefix), "{actual}");
    }
}

#[test]
fn text_protocol_is_deterministic_and_reports_noop_cell_verification() {
    let (mut charts, mut workbooks) = request([10.0, 35.0], "Data!$B$2:$B$3");
    let cell = workbooks
        .get_mut("ppt/embeddings/book.xlsx")
        .and_then(|book| book.sheets.get_mut("Data"))
        .and_then(|sheet| sheet.get_mut("B3"));
    *cell.expect("B3 fixture") = Some(35.0);
    let encoded = encode_chart_binding_request(&charts, &workbooks);
    let first = plan_chart_binding_updates_text(&encoded);
    let second = plan_chart_binding_updates_text(&encoded);
    assert_eq!(first, second);
    assert!(first.starts_with("staged\nC\tppt/charts/chart1.xml\t0\t1\t"), "{first}");
    assert!(first.contains("\nN\tppt/charts/chart1.xml\t0\t1\tppt/embeddings/book.xlsx\tData\tB3\t"), "{first}");
    assert!(!first.contains("\nE\t"), "already-requested workbook cell is a noop: {first}");
    charts.clear();
    assert_eq!(plan_chart_binding_updates_text("bad\n"), plan_chart_binding_updates_text("bad\n"));
}
