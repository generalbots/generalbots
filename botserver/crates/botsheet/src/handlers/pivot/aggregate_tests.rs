//! Tests for the pivot aggregation module (#3789).

use super::*;

/// The seven-row fixture from #3789.
const ROWS: [(&str, &str, f64); 7] = [
    ("A", "East", 10.0),
    ("A", "East", 20.0),
    ("A", "West", 90.0),
    ("B", "East", 50.0),
    ("B", "West", 100.0),
    ("B", "West", 200.0),
    ("B", "West", 300.0),
];

fn run(aggregation: Aggregation) -> AggregatedPivot {
    let mut aggregator = PivotAggregator::new(1);
    for (row, col, amount) in ROWS {
        aggregator.observe_numeric(row.to_string(), col.to_string(), &[Some(amount)]);
    }
    aggregator.finish(&[aggregation])
}

fn cell(pivot: &AggregatedPivot, row: &str, col: &str) -> Option<f64> {
    pivot
        .cells
        .get(&(row.to_string(), col.to_string()))
        .and_then(|values| values.first().copied())
        .flatten()
}

fn row_total(pivot: &AggregatedPivot, row: &str) -> Option<f64> {
    pivot
        .row_totals
        .get(row)
        .and_then(|values| values.first().copied())
        .flatten()
}

fn col_total(pivot: &AggregatedPivot, col: &str) -> Option<f64> {
    pivot
        .col_totals
        .get(col)
        .and_then(|values| values.first().copied())
        .flatten()
}

fn close(actual: Option<f64>, expected: f64) -> bool {
    match actual {
        Some(value) => (value - expected).abs() < 1e-9,
        None => false,
    }
}

fn same(actual: Option<f64>, expected: Option<f64>) -> bool {
    match (actual, expected) {
        (Some(actual), Some(expected)) => (actual - expected).abs() < 1e-9,
        (None, None) => true,
        _ => false,
    }
}

#[test]
fn seven_row_fixture_totals_follow_each_metric() {
    // (aggregation, grand, row A, row B, East, West)
    let expected = [
        (Aggregation::Sum, 770.0, 120.0, 650.0, 80.0, 690.0),
        (Aggregation::Count, 7.0, 3.0, 4.0, 3.0, 4.0),
        (
            Aggregation::Average,
            110.0,
            40.0,
            162.5,
            80.0 / 3.0,
            172.5,
        ),
        (Aggregation::Min, 10.0, 10.0, 50.0, 10.0, 90.0),
        (Aggregation::Max, 300.0, 90.0, 300.0, 50.0, 300.0),
    ];

    for (aggregation, grand, row_a, row_b, east, west) in expected {
        let pivot = run(aggregation);
        assert!(
            close(pivot.grand_totals.first().copied().flatten(), grand),
            "{aggregation:?} grand: {:?} != {grand}",
            pivot.grand_totals
        );
        assert!(
            close(row_total(&pivot, "A"), row_a),
            "{aggregation:?} row A: {:?} != {row_a}",
            row_total(&pivot, "A")
        );
        assert!(
            close(row_total(&pivot, "B"), row_b),
            "{aggregation:?} row B: {:?} != {row_b}",
            row_total(&pivot, "B")
        );
        assert!(
            close(col_total(&pivot, "East"), east),
            "{aggregation:?} East: {:?} != {east}",
            col_total(&pivot, "East")
        );
        assert!(
            close(col_total(&pivot, "West"), west),
            "{aggregation:?} West: {:?} != {west}",
            col_total(&pivot, "West")
        );
    }
}

#[test]
fn seven_row_fixture_cells_are_independent_of_the_metric() {
    let expected = [
        (Aggregation::Sum, 30.0, 90.0, 50.0, 600.0),
        (Aggregation::Count, 2.0, 1.0, 1.0, 3.0),
        (Aggregation::Average, 15.0, 90.0, 50.0, 200.0),
        (Aggregation::Min, 10.0, 90.0, 50.0, 100.0),
        (Aggregation::Max, 20.0, 90.0, 50.0, 300.0),
    ];

    for (aggregation, ae, aw, be, bw) in expected {
        let pivot = run(aggregation);
        assert!(close(cell(&pivot, "A", "East"), ae), "{aggregation:?} A/East");
        assert!(close(cell(&pivot, "A", "West"), aw), "{aggregation:?} A/West");
        assert!(close(cell(&pivot, "B", "East"), be), "{aggregation:?} B/East");
        assert!(close(cell(&pivot, "B", "West"), bw), "{aggregation:?} B/West");
    }
}

#[test]
fn reordering_source_rows_keeps_the_result_equivalent() {
    for aggregation in [
        Aggregation::Sum,
        Aggregation::Count,
        Aggregation::Average,
        Aggregation::Min,
        Aggregation::Max,
    ] {
        let forward = run(aggregation);
        let mut reversed_builder = PivotAggregator::new(1);
        for (row, col, amount) in ROWS.iter().rev() {
            reversed_builder.observe_numeric(
                (*row).to_string(),
                (*col).to_string(),
                &[Some(*amount)],
            );
        }
        let reversed = reversed_builder.finish(&[aggregation]);

        assert_eq!(forward.row_keys, reversed.row_keys);
        assert_eq!(forward.col_keys, reversed.col_keys);
        assert!(
            same(
                forward.grand_totals.first().copied().flatten(),
                reversed.grand_totals.first().copied().flatten(),
            ),
            "{aggregation:?} grand total changed"
        );
        for (row, col, _) in ROWS {
            assert!(
                same(cell(&forward, row, col), cell(&reversed, row, col)),
                "{aggregation:?} cell {row}/{col} changed"
            );
        }
    }
}

#[test]
fn empty_numeric_groups_stay_distinct_from_measured_zero() {
    let mut empty = PivotAggregator::new(1);
    empty.observe_numeric("A".to_string(), "East".to_string(), &[None]);
    let empty = empty.finish(&[Aggregation::Sum]);
    assert_eq!(cell(&empty, "A", "East"), None);
    assert_eq!(row_total(&empty, "A"), None);
    assert_eq!(col_total(&empty, "East"), None);
    assert_eq!(empty.grand_totals.as_slice(), &[None][..]);

    let mut zero = PivotAggregator::new(1);
    zero.observe_numeric("A".to_string(), "East".to_string(), &[Some(0.0)]);
    let zero = zero.finish(&[Aggregation::Sum]);
    assert_eq!(cell(&zero, "A", "East"), Some(0.0));
    assert_eq!(row_total(&zero, "A"), Some(0.0));
    assert_eq!(col_total(&zero, "East"), Some(0.0));
    assert_eq!(zero.grand_totals.as_slice(), &[Some(0.0)][..]);
}

#[test]
fn measures_are_never_added_together() {
    let mut aggregator = PivotAggregator::new(2);
    aggregator.observe_numeric(
        "A".to_string(),
        "East".to_string(),
        &[Some(10.0), Some(100.0)],
    );
    aggregator.observe_numeric(
        "A".to_string(),
        "East".to_string(),
        &[Some(20.0), Some(50.0)],
    );
    let pivot = aggregator.finish(&[Aggregation::Sum, Aggregation::Average]);

    assert_eq!(
        pivot.grand_totals.as_slice(),
        &[Some(30.0), Some(75.0)][..]
    );
    assert_eq!(
        pivot.row_totals.get("A").map(Vec::as_slice),
        Some(&[Some(30.0), Some(75.0)][..])
    );
    assert_eq!(
        pivot
            .cells
            .get(&("A".to_string(), "East".to_string()))
            .map(Vec::as_slice),
        Some(&[Some(30.0), Some(75.0)][..])
    );
}

#[test]
fn negative_values_keep_metric_semantics() {
    let mut aggregator = PivotAggregator::new(1);
    for amount in [-10.0, -20.0, 5.0] {
        aggregator.observe_numeric("A".to_string(), "East".to_string(), &[Some(amount)]);
    }

    let sum = aggregator.clone().finish(&[Aggregation::Sum]);
    assert_eq!(cell(&sum, "A", "East"), Some(-25.0));

    let average = aggregator.clone().finish(&[Aggregation::Average]);
    assert!(close(cell(&average, "A", "East"), -25.0 / 3.0));

    let min = aggregator.clone().finish(&[Aggregation::Min]);
    assert_eq!(cell(&min, "A", "East"), Some(-20.0));

    let max = aggregator.finish(&[Aggregation::Max]);
    assert_eq!(cell(&max, "A", "East"), Some(5.0));
}

#[test]
fn unsupported_aggregations_are_rejected() {
    assert_eq!(Aggregation::parse("MEDIAN"), None);
    assert_eq!(Aggregation::parse("PRODUCT"), None);
    assert_eq!(Aggregation::parse(""), None);
    assert_eq!(Aggregation::parse(" avg "), Some(Aggregation::Average));
    assert_eq!(Aggregation::parse("MEAN"), Some(Aggregation::Average));
    assert_eq!(Aggregation::parse("COUNT"), Some(Aggregation::Count));
    assert_eq!(
        Aggregation::parse("COUNT_NUMBERS"),
        Some(Aggregation::CountNumbers)
    );
    assert_eq!(
        Aggregation::parse("COUNTNUMS"),
        Some(Aggregation::CountNumbers)
    );
}

#[test]
fn count_counts_populated_text_ids_while_count_numbers_reports_zero() {
    let mut aggregator = PivotAggregator::new(1);
    for region in ["East", "East", "West"] {
        aggregator.observe(
            Some(region.to_string()),
            None,
            &[ObservedValue::text()],
        );
    }
    let count = aggregator.clone().finish(&[Aggregation::Count]);
    assert_eq!(cell(&count, "East", ""), Some(2.0));
    assert_eq!(cell(&count, "West", ""), Some(1.0));
    assert_eq!(row_total(&count, "East"), Some(2.0));
    assert_eq!(count.grand_totals, vec![Some(3.0)]);

    let numeric = aggregator.finish(&[Aggregation::CountNumbers]);
    assert_eq!(cell(&numeric, "East", ""), Some(0.0));
    assert_eq!(cell(&numeric, "West", ""), Some(0.0));
    assert_eq!(numeric.grand_totals, vec![Some(0.0)]);
}

#[test]
fn count_counts_zero_and_excludes_empty_and_error_values() {
    let mut aggregator = PivotAggregator::new(1);
    aggregator.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::number(0.0)],
    );
    aggregator.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::empty()],
    );
    aggregator.observe(
        Some("West".to_string()),
        None,
        &[ObservedValue::text()],
    );
    let count = aggregator.clone().finish(&[Aggregation::Count]);
    assert_eq!(cell(&count, "East", ""), Some(1.0));
    assert_eq!(cell(&count, "West", ""), Some(1.0));
    assert_eq!(count.grand_totals, vec![Some(2.0)]);

    let count_numbers = aggregator.finish(&[Aggregation::CountNumbers]);
    assert_eq!(cell(&count_numbers, "East", ""), Some(1.0));
    assert_eq!(cell(&count_numbers, "West", ""), Some(0.0));
}

#[test]
fn unassigned_column_axis_does_not_create_a_blank_member() {
    let mut row_only = PivotAggregator::new(1);
    row_only.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::number(10.0)],
    );
    let pivot = row_only.finish(&[Aggregation::Sum]);
    assert!(pivot.row_axis);
    assert!(!pivot.col_axis);
    assert_eq!(pivot.row_keys, vec!["East".to_string()]);
    assert_eq!(pivot.col_keys, Vec::<String>::new());
    assert_eq!(cell(&pivot, "East", ""), Some(10.0));

    let mut blank = PivotAggregator::new(1);
    blank.observe(
        Some("East".to_string()),
        Some(String::new()),
        &[ObservedValue::number(10.0)],
    );
    let pivot = blank.finish(&[Aggregation::Sum]);
    assert!(pivot.col_axis);
    assert_eq!(pivot.col_keys, vec![String::new()]);
}

#[test]
fn aggregation_tokens_normalize_aliases_and_whitespace() {
    assert_eq!(Aggregation::parse(" sum ").map(Aggregation::token), Some("SUM"));
    assert_eq!(Aggregation::parse("count").map(Aggregation::token), Some("COUNT"));
    assert_eq!(
        Aggregation::parse(" count numbers ").map(Aggregation::token),
        Some("COUNT_NUMBERS")
    );
    assert_eq!(
        Aggregation::parse("COUNTNUMS").map(Aggregation::token),
        Some("COUNT_NUMBERS")
    );
    assert_eq!(
        Aggregation::parse("count_numbers").map(Aggregation::token),
        Some("COUNT_NUMBERS")
    );
    assert_eq!(Aggregation::parse("mean").map(Aggregation::token), Some("AVG"));
    assert_eq!(Aggregation::parse("AVERAGE").map(Aggregation::token), Some("AVG"));
    assert_eq!(Aggregation::parse("min").map(Aggregation::token), Some("MIN"));
    assert_eq!(Aggregation::parse("max").map(Aggregation::token), Some("MAX"));
}

#[test]
fn count_ignores_non_finite_numbers_and_blank_text() {
    let mut aggregator = PivotAggregator::new(1);
    aggregator.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::number(f64::NAN)],
    );
    aggregator.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::number(f64::INFINITY)],
    );
    aggregator.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::empty()],
    );
    aggregator.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::number(0.0)],
    );
    aggregator.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::text()],
    );
    let count = aggregator.clone().finish(&[Aggregation::Count]);
    assert_eq!(cell(&count, "East", ""), Some(2.0));
    assert_eq!(row_total(&count, "East"), Some(2.0));
    assert_eq!(count.grand_totals, vec![Some(2.0)]);

    let numbers = aggregator.finish(&[Aggregation::CountNumbers]);
    assert_eq!(cell(&numbers, "East", ""), Some(1.0));
    assert_eq!(numbers.grand_totals, vec![Some(1.0)]);
}

#[test]
fn unassigned_axes_do_not_emit_phantom_totals() {
    let mut col_only = PivotAggregator::new(1);
    col_only.observe(
        None,
        Some("East".to_string()),
        &[ObservedValue::number(10.0)],
    );
    let pivot = col_only.finish(&[Aggregation::Sum]);
    assert!(!pivot.row_axis);
    assert!(pivot.col_axis);
    assert!(pivot.row_keys.is_empty());
    assert_eq!(pivot.col_keys, vec!["East".to_string()]);
    assert!(pivot.row_totals.is_empty());
    assert_eq!(col_total(&pivot, "East"), Some(10.0));
    assert_eq!(cell(&pivot, "", "East"), Some(10.0));

    let mut row_only = PivotAggregator::new(1);
    row_only.observe(
        Some("East".to_string()),
        None,
        &[ObservedValue::number(10.0)],
    );
    let pivot = row_only.finish(&[Aggregation::Sum]);
    assert!(pivot.row_axis);
    assert!(!pivot.col_axis);
    assert_eq!(row_total(&pivot, "East"), Some(10.0));
    assert!(pivot.col_totals.is_empty());
}
