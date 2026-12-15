use super::aggregate::AggregatedPivot;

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

pub(super) fn build_pivot_worksheet(
    aggregated: &AggregatedPivot,
    value_specs: &[(u32, String)],
) -> crate::types::Worksheet {
    use std::collections::HashMap;
    let mut data: HashMap<String, crate::types::CellData> = HashMap::new();
    let measure_count = value_specs.len();
    let row_keys = &aggregated.row_keys;
    let col_keys = &aggregated.col_keys;
    let empty_key = String::new();
    let ckeys: Vec<&String> = if col_keys.is_empty() {
        vec![&empty_key]
    } else {
        col_keys.iter().collect()
    };

    let mut col = 0u32;
    data.insert(format!("0,{col}"), cell_str("Row"));
    col += 1;
    if col_keys.is_empty() {
        for (_, aggregation) in value_specs {
            data.insert(format!("0,{col}"), cell_str(aggregation));
            col += 1;
        }
    } else {
        for col_key in &ckeys {
            let label = if col_key.is_empty() {
                "(blank)".to_string()
            } else {
                col_key.replace('\0', " / ")
            };
            for (_, aggregation) in value_specs {
                let head = if measure_count > 1 {
                    format!("{label} ({aggregation})")
                } else {
                    label.clone()
                };
                data.insert(format!("0,{col}"), cell_str(&head));
                col += 1;
            }
        }
    }
    for (measure, (_, aggregation)) in value_specs.iter().enumerate() {
        let head = if measure_count > 1 {
            format!("Total ({aggregation})")
        } else {
            "Total".to_string()
        };
        data.insert(format!("0,{col}"), cell_str(&head));
        if measure + 1 < measure_count {
            col += 1;
        }
    }

    for (row_index, row_key) in row_keys.iter().enumerate() {
        let row = (row_index + 1) as u32;
        let label = if row_key.is_empty() {
            "(blank)".to_string()
        } else {
            row_key.replace('\0', " / ")
        };
        data.insert(format!("{row},0"), cell_str(&label));

        let mut column = 1u32;
        for col_key in &ckeys {
            let values = aggregated
                .cells
                .get(&(row_key.clone(), (*col_key).clone()));
            for measure in 0..measure_count {
                let value = values
                    .and_then(|values| values.get(measure).copied())
                    .flatten();
                data.insert(format!("{row},{column}"), cell_str(&value_text(value)));
                column += 1;
            }
        }
        for measure in 0..measure_count {
            let value = aggregated
                .row_totals
                .get(row_key)
                .and_then(|values| values.get(measure).copied())
                .flatten();
            data.insert(format!("{row},{column}"), cell_str(&value_text(value)));
            if measure + 1 < measure_count {
                column += 1;
            }
        }
    }

    let total_row = (row_keys.len() + 1) as u32;
    data.insert(format!("{total_row},0"), cell_str("Total"));
    let mut column = 1u32;
    for col_key in &ckeys {
        let values = aggregated.col_totals.get(*col_key);
        for measure in 0..measure_count {
            let value = values
                .and_then(|values| values.get(measure).copied())
                .flatten();
            data.insert(
                format!("{total_row},{column}"),
                cell_str(&value_text(value)),
            );
            column += 1;
        }
    }
    for measure in 0..measure_count {
        let value = aggregated.grand_totals.get(measure).copied().flatten();
        data.insert(
            format!("{total_row},{column}"),
            cell_str(&value_text(value)),
        );
        if measure + 1 < measure_count {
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
    use super::super::aggregate::{AggregatedPivot, Aggregation, PivotAggregator};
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
            aggregator.observe(row.to_string(), col.to_string(), &[Some(amount)]);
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
            let worksheet = build_pivot_worksheet(&pivot, &[(2u32, "Amount".to_string())]);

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
}
