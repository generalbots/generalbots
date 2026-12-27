//! Offline planner tests (#4838): typed identity, stable indexes, validation.

use super::*;

fn plan(columns: usize, rows: &[Vec<PivotCacheValue>]) -> PivotCachePlan {
    plan_pivot_items(columns, rows).expect("valid cache plan")
}

#[test]
fn typed_identity_keeps_text_ids_numbers_and_missing_distinct() {
    let keys = [
        PivotCacheValue::Text("001".to_string()),
        PivotCacheValue::Text("1".to_string()),
        PivotCacheValue::Number(1.0),
        PivotCacheValue::Number(0.0),
        PivotCacheValue::Blank,
        PivotCacheValue::Text(String::new()),
        PivotCacheValue::Bool(true),
        PivotCacheValue::Error("#DIV/0!".to_string()),
    ];
    for (index, left) in keys.iter().enumerate() {
        for right in keys.iter().skip(index + 1) {
            assert_ne!(left, right, "{left:?} must differ from {right:?}");
        }
    }
    let planned = plan(
        1,
        &[
            vec![PivotCacheValue::Text("001".to_string())],
            vec![PivotCacheValue::Text("1".to_string())],
            vec![PivotCacheValue::Number(1.0)],
            vec![PivotCacheValue::Blank],
            vec![PivotCacheValue::Text(String::new())],
        ],
    );
    let field = &planned.fields[0];
    assert_eq!(
        field.shared_items,
        vec![
            PivotCacheValue::Text("001".to_string()),
            PivotCacheValue::Text("1".to_string()),
            PivotCacheValue::Number(1.0),
            PivotCacheValue::Text(String::new()),
        ]
    );
    assert!(field.contains_blank);
    assert!(field.contains_string);
    assert!(field.contains_number);
    assert!(field.contains_integer);
    assert!(field.contains_mixed_types);
    assert_eq!(
        planned.records.iter().map(|r| r.cells[0]).collect::<Vec<_>>(),
        vec![Some(0), Some(1), Some(2), None, Some(3)]
    );
}

#[test]
fn fixture_groups_001_to_15_and_1_to_20_without_numeric_collapse() {
    let rows = [
        ("001", 10.0),
        ("1", 20.0),
        ("001", 5.0),
    ]
    .map(|(code, amount)| {
        vec![
            PivotCacheValue::Text(code.to_string()),
            PivotCacheValue::Number(amount),
        ]
    });
    let planned = plan(2, &rows);
    assert_eq!(
        planned.fields[0].shared_items,
        vec![
            PivotCacheValue::Text("001".to_string()),
            PivotCacheValue::Text("1".to_string()),
        ]
    );
    let mut groups = std::collections::BTreeMap::new();
    let mut total = 0.0;
    for record in &planned.records {
        let label = match &planned.fields[0].shared_items[record.cells[0].expect("code") as usize] {
            PivotCacheValue::Text(text) => text.clone(),
            other => panic!("unexpected code item {other:?}"),
        };
        let number = match &planned.fields[1].shared_items[record.cells[1].expect("amount") as usize] {
            PivotCacheValue::Number(number) => *number,
            other => panic!("unexpected amount item {other:?}"),
        };
        *groups.entry(label).or_insert(0.0) += number;
        total += number;
    }
    assert_eq!(groups["001"], 15.0);
    assert_eq!(groups["1"], 20.0);
    assert_eq!(total, 35.0);
}

#[test]
fn duplicate_values_share_one_stable_index_and_planning_is_deterministic() {
    let rows = vec![
        vec![
            PivotCacheValue::Number(7.0),
            PivotCacheValue::Bool(false),
        ],
        vec![
            PivotCacheValue::Number(7.0),
            PivotCacheValue::Text("FALSE".to_string()),
        ],
        vec![
            PivotCacheValue::Number(0.0),
            PivotCacheValue::Bool(false),
        ],
    ];
    let first = plan(2, &rows);
    let second = plan(2, &rows);
    assert_eq!(first, second);
    assert_eq!(first.fields[0].shared_items.len(), 2);
    assert_eq!(first.records[0].cells[0], first.records[1].cells[0]);
    assert_eq!(first.fields[1].shared_items.len(), 2);
    assert!(!first.fields[0].contains_blank);
    assert!(first.fields[0].contains_integer);
}

#[test]
fn legacy_cells_never_parse_leading_zero_ids_as_numbers() {
    assert_eq!(
        PivotCacheValue::from_cell(None, Some("001")),
        PivotCacheValue::Text("001".to_string())
    );
    assert_eq!(
        PivotCacheValue::from_cell(None, Some("1")),
        PivotCacheValue::Number(1.0)
    );
    assert_eq!(
        PivotCacheValue::from_cell(Some(&CellValue::Text("1".to_string())), Some("1")),
        PivotCacheValue::Text("1".to_string())
    );
    assert_eq!(
        PivotCacheValue::from_cell(None, Some("")),
        PivotCacheValue::Text(String::new())
    );
    assert_eq!(
        PivotCacheValue::from_cell(Some(&CellValue::Empty), Some("cached")),
        PivotCacheValue::Blank
    );
    assert_eq!(
        PivotCacheValue::from_cell(Some(&CellValue::Number(f64::NAN)), None),
        PivotCacheValue::Error("#NUM!".to_string())
    );
    assert_eq!(
        PivotCacheValue::from_cell(Some(&CellValue::Bool(false)), None),
        PivotCacheValue::Bool(false)
    );
    assert_eq!(
        PivotCacheValue::from_cell(None, Some("#div/0!")),
        PivotCacheValue::Error("#DIV/0!".to_string())
    );
}

#[test]
fn bad_indexes_widths_and_duplicates_are_rejected() {
    let mut invalid = plan(
        1,
        &[vec![PivotCacheValue::Text("001".to_string())]],
    );
    invalid.records[0].cells[0] = Some(9);
    let error = invalid.validate().expect_err("out-of-range index");
    assert_eq!(
        error,
        PivotCacheError::UnresolvedItemIndex {
            column: 0,
            record: 0,
            index: 9,
            count: 1,
        }
    );
    assert!(invalid.resolve(0, 9).is_none());
    assert!(error.to_string().contains("unresolved"));

    let width_error = plan_pivot_items(
        2,
        &[vec![PivotCacheValue::Text("one".to_string())]],
    )
    .expect_err("row width mismatch");
    assert_eq!(
        width_error,
        PivotCacheError::WidthMismatch {
            row: 0,
            expected: 2,
            actual: 1,
        }
    );

    let mut duplicate = plan(
        1,
        &[vec![PivotCacheValue::Text("one".to_string())]],
    );
    duplicate.fields[0]
        .shared_items
        .push(PivotCacheValue::Text("one".to_string()));
    assert!(matches!(
        duplicate.validate(),
        Err(PivotCacheError::DuplicateSharedItem { .. })
    ));
    let mut blank_item = plan(
        1,
        &[vec![PivotCacheValue::Text("one".to_string())]],
    );
    blank_item.fields[0].shared_items.push(PivotCacheValue::Blank);
    assert!(matches!(
        blank_item.validate(),
        Err(PivotCacheError::BlankSharedItem { .. })
    ));
}

#[test]
fn all_blank_rows_are_skipped_but_empty_text_rows_survive() {
    let planned = plan(
        2,
        &[
            vec![PivotCacheValue::Blank, PivotCacheValue::Blank],
            vec![
                PivotCacheValue::Text(String::new()),
                PivotCacheValue::Blank,
            ],
            vec![PivotCacheValue::Blank, PivotCacheValue::Blank],
        ],
    );
    assert_eq!(planned.records.len(), 1);
    assert_eq!(planned.records[0].cells[0], Some(0));
    assert_eq!(planned.records[0].cells[1], None);
    assert_eq!(
        planned.fields[0].shared_items,
        vec![PivotCacheValue::Text(String::new())]
    );
    assert!(!planned.fields[0].contains_blank);
    assert!(planned.fields[1].contains_blank);
}
