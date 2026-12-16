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
        aggregator.observe(row.to_string(), col.to_string(), &[Some(amount)]);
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
            reversed_builder.observe(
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
    empty.observe("A".to_string(), "East".to_string(), &[None]);
    let empty = empty.finish(&[Aggregation::Sum]);
    assert_eq!(cell(&empty, "A", "East"), None);
    assert_eq!(row_total(&empty, "A"), None);
    assert_eq!(col_total(&empty, "East"), None);
    assert_eq!(empty.grand_totals.as_slice(), &[None][..]);

    let mut zero = PivotAggregator::new(1);
    zero.observe("A".to_string(), "East".to_string(), &[Some(0.0)]);
    let zero = zero.finish(&[Aggregation::Sum]);
    assert_eq!(cell(&zero, "A", "East"), Some(0.0));
    assert_eq!(row_total(&zero, "A"), Some(0.0));
    assert_eq!(col_total(&zero, "East"), Some(0.0));
    assert_eq!(zero.grand_totals.as_slice(), &[Some(0.0)][..]);
}

#[test]
fn measures_are_never_added_together() {
    let mut aggregator = PivotAggregator::new(2);
    aggregator.observe(
        "A".to_string(),
        "East".to_string(),
        &[Some(10.0), Some(100.0)],
    );
    aggregator.observe(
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
        aggregator.observe("A".to_string(), "East".to_string(), &[Some(amount)]);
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
}
