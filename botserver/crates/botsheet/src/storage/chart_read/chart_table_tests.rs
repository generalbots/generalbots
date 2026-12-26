//! Table-shape resolution tests split from `chart_ranges` to stay under the
//! file size ceiling.

use super::super::chart_table::resolve_chart_data;
use super::{resolve_values_checked, RangeStatus};
use crate::types::{CellData, Worksheet};
use std::collections::HashMap;

fn cell(value: &str) -> CellData {
    CellData {
        value: Some(value.to_string()),
        typed: None,
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn sheet(name: &str, rows: &[(u32, u32, &str)]) -> Worksheet {
    let mut data = HashMap::new();
    for (row, col, value) in rows {
        data.insert(format!("{row},{col}"), cell(value));
    }
    Worksheet {
        name: name.to_string(),
        data,
        ..Worksheet::default()
    }
}

#[test]
fn lower_row_text_does_not_turn_first_row_into_a_header() {
    let worksheets = vec![sheet(
        "Plan1",
        &[
            (0, 0, "10"),
            (0, 1, "1"),
            (1, 0, "20"),
            (1, 1, "2"),
            (2, 0, "30"),
            (2, 1, "n/a"),
        ],
    )];
    let data = resolve_chart_data("A1:B3", None, 0, &worksheets);
    assert_eq!(data.series.len(), 2);
    assert_eq!(data.series[0].values, vec![10.0, 20.0, 30.0]);
    assert_eq!(data.series[1].values, vec![1.0, 2.0]);
}

#[test]
fn canonical_refs_quote_numeric_and_apostrophe_sheet_names() {
    let worksheets = vec![sheet(
        "2026",
        &[
            (0, 0, "Month"),
            (0, 1, "Sales"),
            (1, 0, "Jan"),
            (1, 1, "10"),
            (2, 0, "Feb"),
            (2, 1, "20"),
        ],
    )];
    let data = resolve_chart_data("A1:B3", None, 0, &worksheets);
    assert_eq!(
        data.series[0].values_ref.as_deref(),
        Some("'2026'!$B$2:$B$3")
    );
    assert_eq!(
        data.series[0].categories_ref.as_deref(),
        Some("'2026'!$A$2:$A$3")
    );

    let apostrophe = vec![sheet("Bob's Data", &[(0, 0, "10"), (1, 0, "20")])];
    assert_eq!(
        resolve_chart_data("A1:A2", None, 0, &apostrophe)
            .series[0]
            .values_ref
            .as_deref(),
        Some("'Bob''s Data'!$A$1:$A$2")
    );
}

#[test]
fn explicit_label_range_can_live_on_another_sheet() {
    let worksheets = vec![
        sheet("Plan1", &[(0, 0, "1"), (0, 1, "2"), (1, 0, "3"), (1, 1, "4")]),
        sheet("Labels", &[(0, 0, "North"), (1, 0, "South")]),
    ];
    let data = resolve_chart_data("A1:B2", Some("'Labels'!A1:A2"), 0, &worksheets);
    assert_eq!(data.labels, vec!["North", "South"]);
    assert_eq!(data.series.len(), 2);
    assert_eq!(data.series[0].values, vec![1.0, 3.0]);
    assert_eq!(data.series[0].categories, vec!["North", "South"]);
    assert_eq!(
        data.series[1].categories_ref.as_deref(),
        Some("Labels!$A$1:$A$2")
    );
}

#[test]
fn non_contiguous_areas_share_first_labels_and_categories_ref() {
    let worksheets = vec![sheet(
        "Plan1",
        &[
            (0, 0, "Month"),
            (0, 1, "Sales"),
            (0, 2, "Cost"),
            (1, 0, "Jan"),
            (1, 1, "-40"),
            (1, 2, "5"),
            (2, 0, "Feb"),
            (2, 1, "80"),
            (2, 2, "12"),
        ],
    )];
    let data = resolve_chart_data("A1:B3,C1:C3", None, 0, &worksheets);
    assert_eq!(data.labels, vec!["Jan", "Feb"]);
    assert_eq!(data.series.len(), 2);
    assert_eq!(data.series[0].categories, vec!["Jan", "Feb"]);
    assert_eq!(data.series[1].categories, vec!["Jan", "Feb"]);
    assert_eq!(
        data.series[1].categories_ref.as_deref(),
        Some("Plan1!$A$2:$A$3")
    );
}

#[test]
fn out_of_bounds_default_sheet_is_reported_not_panicked() {
    let worksheets = vec![sheet("Plan1", &[(0, 0, "1")])];
    let (values, status) = resolve_values_checked("A1", 4, &worksheets);
    assert!(values.is_empty());
    assert_eq!(status, RangeStatus::MissingSheet);
}
