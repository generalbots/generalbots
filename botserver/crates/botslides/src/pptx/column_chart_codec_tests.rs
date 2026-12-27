//! #4843 — column chart text protocol and native/WASM parity fixtures.

use super::{
    build_column_chart_text, decode_column_chart_request, encode_column_chart_outcome,
    encode_column_chart_request,
};
use super::super::column_chart::{
    build_column_chart, ColumnChartGeometry, ColumnChartInput, ColumnChartSeriesInput,
};

fn request(values: Vec<f64>, categories: Vec<&str>, chart_type: &str) -> ColumnChartInput {
    ColumnChartInput {
        chart_type: chart_type.to_string(),
        title: String::new(),
        categories: categories.into_iter().map(str::to_string).collect(),
        series: vec![ColumnChartSeriesInput {
            name: "Units".to_string(),
            values,
        }],
        geometry: ColumnChartGeometry {
            x: 80.0,
            y: 90.0,
            width: 460.0,
            height: 260.0,
            rotation: 0.0,
        },
    }
}

#[test]
fn request_codec_round_trips_escaped_text_and_preserves_order() {
    let input = ColumnChartInput {
        chart_type: "column".to_string(),
        title: "May%June\tSales".to_string(),
        categories: vec!["May".to_string(), "June%".to_string()],
        series: vec![ColumnChartSeriesInput {
            name: "Units\t".to_string(),
            values: vec![3.0, 8.0],
        }],
        geometry: ColumnChartGeometry {
            x: 80.0,
            y: 90.0,
            width: 460.0,
            height: 260.0,
            rotation: 15.0,
        },
    };
    let encoded = encode_column_chart_request(&input);
    let decoded = decode_column_chart_request(&encoded).expect("decode request");
    assert_eq!(decoded, input);
    assert_eq!(encode_column_chart_request(&decoded), encoded);
}

#[test]
fn native_outcome_and_text_protocol_are_identical() {
    let input = request(vec![3.0, 8.0], vec!["May", "June"], "column");
    let encoded = encode_column_chart_request(&input);
    let expected = encode_column_chart_outcome(&build_column_chart(&input));
    let actual = build_column_chart_text(&encoded);
    assert_eq!(actual, expected);
    assert!(actual.starts_with("ok\nT\tcolumn\n"), "{actual}");
    assert!(actual.contains("\nA\tSheet1!$A$2:$A$3\n"), "{actual}");
    assert!(
        actual.contains("\nS\t0\tUnits\tB1\tSheet1!$B$2:$B$3\tB2,B3\t"),
        "{actual}"
    );

    let edited = request(vec![3.0, 9.0], vec!["May", "June"], "column");
    let edited_encoded = encode_column_chart_request(&edited);
    let edited_actual = build_column_chart_text(&edited_encoded);
    assert!(edited_actual.contains("\tB1\tSheet1!$B$2:$B$3\tB2,B3\t"));
    assert_ne!(edited_actual, actual);
}

#[test]
fn diagnostics_match_between_text_protocol_and_builder() {
    for input in [
        request(vec![3.0], vec!["May", "June"], "column"),
        request(vec![3.0, 8.0], vec!["May", "June"], "bar"),
        request(vec![3.0, 8.0], vec!["May", "June"], "column-stacked"),
    ] {
        let encoded = encode_column_chart_request(&input);
        assert_eq!(
            build_column_chart_text(&encoded),
            encode_column_chart_outcome(&build_column_chart(&input))
        );
    }
    assert_eq!(
        build_column_chart_text("bad\n"),
        "refused\tmalformed-encoding\tunsupported column chart protocol\n"
    );
}
