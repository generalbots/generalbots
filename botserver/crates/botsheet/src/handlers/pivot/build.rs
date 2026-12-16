use super::aggregate::AggregatedPivot;
use super::ValueSpec;

pub(super) fn cell_str(v: &str) -> crate::types::CellData {
    crate::types::CellData {
        value: Some(v.to_string()),
        typed: Some(botsheet_core::engine::CellValue::parse(v)),
        formula: None,
        style: None,
        format: None,
        note: None,
        locked: None,
        has_comment: None,
        array_formula_id: None,
    }
}

fn value_text(value: Option<f64>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => String::new(),
    }
}

fn key_label(key: &str) -> String {
    if key.is_empty() {
        "(blank)".to_string()
    } else {
        key.replace('\0', " / ")
    }
}

fn measure_label(spec: &ValueSpec) -> String {
    format!("{} ({})", spec.field, spec.aggregation)
}

fn value_at(values: Option<&Vec<Option<f64>>>, measure: usize) -> Option<f64> {
    values
        .and_then(|values| values.get(measure).copied())
        .flatten()
}

pub(super) fn build_pivot_worksheet(
    aggregated: &AggregatedPivot,
    value_specs: &[ValueSpec],
    row_label: &str,
) -> crate::types::Worksheet {
    use std::collections::HashMap;
    let mut data: HashMap<String, crate::types::CellData> = HashMap::new();
    let measure_count = value_specs.len();
    let row_keys = &aggregated.row_keys;
    let col_keys = &aggregated.col_keys;
    let has_row_axis = aggregated.row_axis;
    let has_col_axis = aggregated.col_axis;

    let mut col = 0u32;
    data.insert(format!("0,{col}"), cell_str(row_label));
    col += 1;
    if !has_col_axis {
        for spec in value_specs {
            data.insert(format!("0,{col}"), cell_str(&measure_label(spec)));
            col += 1;
        }
    } else {
        for col_key in col_keys {
            let label = key_label(col_key);
            for spec in value_specs {
                let head = if measure_count > 1 {
                    format!("{label} ({})", spec.aggregation)
                } else {
                    label.clone()
                };
                data.insert(format!("0,{col}"), cell_str(&head));
                col += 1;
            }
        }
        for spec in value_specs {
            let head = if measure_count > 1 {
                format!("Total ({})", spec.aggregation)
            } else {
                "Total".to_string()
            };
            data.insert(format!("0,{col}"), cell_str(&head));
            col += 1;
        }
    }

    if has_row_axis {
        for (row_index, row_key) in row_keys.iter().enumerate() {
            let row = (row_index + 1) as u32;
            data.insert(format!("{row},0"), cell_str(&key_label(row_key)));

            let mut column = 1u32;
            if !has_col_axis {
                let values = aggregated.cells.get(&(row_key.clone(), String::new()));
                for measure in 0..measure_count {
                    data.insert(
                        format!("{row},{column}"),
                        cell_str(&value_text(value_at(values, measure))),
                    );
                    column += 1;
                }
            } else {
                for col_key in col_keys {
                    let values = aggregated
                        .cells
                        .get(&(row_key.clone(), col_key.clone()));
                    if values.is_none() {
                        // Keep the matrix sparse (#4215): unobserved
                        // combinations stay absent instead of becoming
                        // explicit blank cells.
                        column += measure_count as u32;
                        continue;
                    }
                    for measure in 0..measure_count {
                        data.insert(
                            format!("{row},{column}"),
                            cell_str(&value_text(value_at(values, measure))),
                        );
                        column += 1;
                    }
                }
                let totals = aggregated.row_totals.get(row_key);
                for measure in 0..measure_count {
                    data.insert(
                        format!("{row},{column}"),
                        cell_str(&value_text(value_at(totals, measure))),
                    );
                    column += 1;
                }
            }
        }
    }

    let total_row = if has_row_axis {
        (row_keys.len() + 1) as u32
    } else {
        1u32
    };
    data.insert(format!("{total_row},0"), cell_str("Total"));
    let mut column = 1u32;
    if !has_col_axis {
        for (measure, _) in value_specs.iter().enumerate() {
            let value = aggregated.grand_totals.get(measure).copied().flatten();
            data.insert(
                format!("{total_row},{column}"),
                cell_str(&value_text(value)),
            );
            column += 1;
        }
    } else {
        for col_key in col_keys {
            let values = aggregated.col_totals.get(col_key);
            for measure in 0..measure_count {
                data.insert(
                    format!("{total_row},{column}"),
                    cell_str(&value_text(value_at(values, measure))),
                );
                column += 1;
            }
        }
        for (measure, _) in value_specs.iter().enumerate() {
            let value = aggregated.grand_totals.get(measure).copied().flatten();
            data.insert(
                format!("{total_row},{column}"),
                cell_str(&value_text(value)),
            );
            column += 1;
        }
    }

    crate::types::Worksheet {
        name: "Pivot".to_string(),
        data,
        column_widths: None,
        row_heights: None,
        frozen_rows: None,
        frozen_cols: None,
        merged_cells: None,
        filters: None,
        hidden_rows: None,
        hidden_columns: None,
        validations: None,
        conditional_formats: None,
        charts: None,
        comments: None,
        protection: None,
        array_formulas: None,
        tables: None,
        sheet_state: None,
        hyperlinks: None,
        print_setup: None,
        autofilter: None,
        row_page_breaks: None,
        column_page_breaks: None,
        images: None,
        print_areas: None,
        rich_text: None,
        pivots: None,
    }
}

#[cfg(test)]
mod tests {
    //! The saved Pivot tab must show the same totals as the API (#3789).

    use super::build_pivot_worksheet;
    use super::super::aggregate::{
        AggregatedPivot, Aggregation, ObservedValue, PivotAggregator,
    };
    use super::super::ValueSpec;
    use crate::types::Worksheet;

    /// The seven-row fixture from #3789: four groups of size 2, 1, 1 and 3.
    const ROWS: [(&str, &str, f64); 7] = [
        ("A", "East", 10.0),
        ("A", "East", 20.0),
        ("A", "West", 90.0),
        ("B", "East", 50.0),
        ("B", "West", 100.0),
        ("B", "West", 200.0),
        ("B", "West", 300.0),
    ];

    fn aggregated(aggregation: Aggregation) -> AggregatedPivot {
        let mut aggregator = PivotAggregator::new(1);
        for (row, col, amount) in ROWS {
            aggregator.observe_numeric(row.to_string(), col.to_string(), &[Some(amount)]);
        }
        aggregator.finish(&[aggregation])
    }

    fn value_at(worksheet: &Worksheet, row: u32, col: u32) -> Option<f64> {
        worksheet
            .data
            .get(&format!("{row},{col}"))
            .and_then(|cell| cell.value.as_deref())
            .and_then(|text| text.parse::<f64>().ok())
    }

    fn close(actual: Option<f64>, expected: f64) -> bool {
        match actual {
            Some(value) => (value - expected).abs() < 1e-9,
            None => false,
        }
    }

    #[test]
    fn materialized_totals_recompute_from_source_rows() {
        // header / A / B on rows 0..=2, totals on row 3; East, West, Total on columns 1..=3.
        let expected = [
            (Aggregation::Sum, 770.0, 120.0, 650.0, 80.0, 690.0),
            (Aggregation::Count, 7.0, 3.0, 4.0, 3.0, 4.0),
            (Aggregation::Average, 110.0, 40.0, 162.5, 80.0 / 3.0, 172.5),
            (Aggregation::Min, 10.0, 10.0, 50.0, 10.0, 90.0),
            (Aggregation::Max, 300.0, 90.0, 300.0, 50.0, 300.0),
        ];

        for (aggregation, grand, row_a, row_b, east, west) in expected {
            let pivot = aggregated(aggregation);
            let specs = vec![ValueSpec {
                column: 2,
                field: "Amount".to_string(),
                aggregation: "SUM".to_string(),
            }];
            let worksheet = build_pivot_worksheet(&pivot, &specs, "Row");

            assert!(
                close(value_at(&worksheet, 3, 3), grand),
                "{aggregation:?} grand total"
            );
            assert!(
                close(value_at(&worksheet, 1, 3), row_a),
                "{aggregation:?} row A total"
            );
            assert!(
                close(value_at(&worksheet, 2, 3), row_b),
                "{aggregation:?} row B total"
            );
            assert!(
                close(value_at(&worksheet, 3, 1), east),
                "{aggregation:?} East total"
            );
            assert!(
                close(value_at(&worksheet, 3, 2), west),
                "{aggregation:?} West total"
            );
        }
    }

    #[test]
    fn row_only_pivot_has_one_measure_column_and_no_blank_column() {
        let mut aggregator = PivotAggregator::new(1);
        for region in ["East", "East", "West"] {
            aggregator.observe(
                Some(region.to_string()),
                None,
                &[ObservedValue::text()],
            );
        }
        let pivot = aggregator.finish(&[Aggregation::Count]);
        assert!(pivot.row_axis);
        assert!(!pivot.col_axis);
        assert_eq!(pivot.col_keys, Vec::<String>::new());
        assert_eq!(pivot.row_keys, vec!["East".to_string(), "West".to_string()]);

        let specs = vec![ValueSpec {
            column: 2,
            field: "OrderID".to_string(),
            aggregation: "COUNT".to_string(),
        }];
        let worksheet = build_pivot_worksheet(&pivot, &specs, "Region");
        let text = |row: u32, col: u32| {
            worksheet
                .data
                .get(&format!("{row},{col}"))
                .and_then(|cell| cell.value.as_deref())
                .unwrap_or("")
                .to_string()
        };
        assert_eq!(text(0, 0), "Region");
        assert_eq!(text(0, 1), "OrderID (COUNT)");
        assert!(!text(0, 2).contains("Total"), "row-only must not add a duplicate total column");
        assert_eq!(text(1, 0), "East");
        assert_eq!(text(1, 1), "2");
        assert_eq!(text(2, 0), "West");
        assert_eq!(text(2, 1), "1");
        assert_eq!(text(3, 0), "Total");
        assert_eq!(text(3, 1), "3");
    }

    #[test]
    fn assigned_blank_member_stays_labeled_blank() {
        let mut aggregator = PivotAggregator::new(1);
        aggregator.observe(
            Some("East".to_string()),
            Some(String::new()),
            &[ObservedValue::number(10.0)],
        );
        aggregator.observe(
            Some("West".to_string()),
            Some("North".to_string()),
            &[ObservedValue::number(80.0)],
        );
        let pivot = aggregator.finish(&[Aggregation::Sum]);
        assert_eq!(pivot.col_keys, vec![String::new(), "North".to_string()]);
        let specs = vec![ValueSpec {
            column: 2,
            field: "Sales".to_string(),
            aggregation: "SUM".to_string(),
        }];
        let worksheet = build_pivot_worksheet(&pivot, &specs, "Region");
        let header = |col: u32| {
            worksheet
                .data
                .get(&format!("0,{col}"))
                .and_then(|cell| cell.value.as_deref())
                .unwrap_or("")
                .to_string()
        };
        assert_eq!(header(0), "Region");
        assert_eq!(header(1), "(blank)");
        assert_eq!(header(2), "North");
        assert_eq!(header(3), "Total");
    }
}
