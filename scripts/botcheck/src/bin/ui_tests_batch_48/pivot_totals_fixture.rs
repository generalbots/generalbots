//! Row-based pivot oracle and minimal renderer mirror for #3789/#4213.

use std::collections::{BTreeMap, BTreeSet};

const ROWS: &[(&str, &str, f64)] = &[
    ("A", "East", 10.0),
    ("A", "East", 20.0),
    ("A", "West", 90.0),
    ("B", "East", 50.0),
    ("B", "West", 100.0),
    ("B", "West", 200.0),
    ("B", "West", 300.0),
];

pub(crate) struct Expected {
    pub(crate) row_a: f64,
    pub(crate) row_b: f64,
    pub(crate) east: f64,
    pub(crate) west: f64,
    pub(crate) grand: f64,
    pub(crate) cells: [f64; 4],
}

pub(crate) fn expected_for(agg: &str) -> Expected {
    match agg {
        "SUM" => Expected {
            row_a: 120.0,
            row_b: 650.0,
            east: 80.0,
            west: 690.0,
            grand: 770.0,
            cells: [30.0, 90.0, 50.0, 600.0],
        },
        "COUNT" => Expected {
            row_a: 3.0,
            row_b: 4.0,
            east: 3.0,
            west: 4.0,
            grand: 7.0,
            cells: [2.0, 1.0, 1.0, 3.0],
        },
        "AVG" => Expected {
            row_a: 40.0,
            row_b: 162.5,
            east: 80.0 / 3.0,
            west: 172.5,
            grand: 110.0,
            cells: [15.0, 90.0, 50.0, 200.0],
        },
        "MIN" => Expected {
            row_a: 10.0,
            row_b: 50.0,
            east: 10.0,
            west: 90.0,
            grand: 10.0,
            cells: [10.0, 90.0, 50.0, 100.0],
        },
        "MAX" => Expected {
            row_a: 90.0,
            row_b: 300.0,
            east: 50.0,
            west: 300.0,
            grand: 300.0,
            cells: [20.0, 90.0, 50.0, 300.0],
        },
        other => { assert!(false, "unsupported aggregation {other}"); loop {} },
    }
}

fn aggregate(numbers: &[f64], agg: &str) -> f64 {
    match agg {
        "SUM" => numbers.iter().sum(),
        "COUNT" => numbers.len() as f64,
        "AVG" | "AVERAGE" | "MEAN" => {
            numbers.iter().sum::<f64>() / numbers.len() as f64
        }
        "MIN" => numbers
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min),
        "MAX" => numbers
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max),
        other => { assert!(false, "unsupported aggregation {other}"); loop {} },
    }
}

pub(crate) struct OracleResult {
    pub(crate) row_keys: Vec<String>,
    pub(crate) col_keys: Vec<String>,
    pub(crate) cells: BTreeMap<String, f64>,
    pub(crate) row_totals: BTreeMap<String, f64>,
    pub(crate) col_totals: BTreeMap<String, f64>,
    pub(crate) grand_total: f64,
}

pub(crate) fn pivot_result(agg: &str) -> OracleResult {
    let mut cells: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut rows: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut cols: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    let mut all = Vec::new();
    let mut row_key_set = BTreeSet::new();
    let mut col_key_set = BTreeSet::new();
    for &(category, region, amount) in ROWS {
        row_key_set.insert(category.to_string());
        col_key_set.insert(region.to_string());
        let cell_key = format!("{category}\0{region}");
        cells.entry(cell_key).or_default().push(amount);
        rows.entry(category.to_string()).or_default().push(amount);
        cols.entry(region.to_string()).or_default().push(amount);
        all.push(amount);
    }
    let row_keys: Vec<String> = row_key_set.into_iter().collect();
    let col_keys: Vec<String> = col_key_set.into_iter().collect();
    let mut out_cells = BTreeMap::new();
    for (key, values) in cells {
        out_cells.insert(format!("{key}\u{0}0"), aggregate(&values, agg));
    }
    let mut out_rows = BTreeMap::new();
    for key in &row_keys {
        let values = rows.get(key).map(Vec::as_slice).unwrap_or(&[]);
        out_rows.insert(key.clone(), aggregate(values, agg));
    }
    let mut out_cols = BTreeMap::new();
    for key in &col_keys {
        let values = cols.get(key).map(Vec::as_slice).unwrap_or(&[]);
        out_cols.insert(key.clone(), aggregate(values, agg));
    }
    OracleResult {
        row_keys,
        col_keys,
        cells: out_cells,
        row_totals: out_rows,
        col_totals: out_cols,
        grand_total: aggregate(&all, agg),
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Measure {
    pub(crate) field: String,
    pub(crate) agg: String,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct PivotResult {
    pub(crate) row_keys: Vec<String>,
    pub(crate) col_keys: Vec<String>,
    pub(crate) row_fields: Option<Vec<String>>,
    pub(crate) col_fields: Option<Vec<String>>,
    pub(crate) row_label: Option<String>,
    pub(crate) values: Option<Vec<Measure>>,
    pub(crate) cells: BTreeMap<String, Option<f64>>,
    pub(crate) row_totals: BTreeMap<String, Option<f64>>,
    pub(crate) col_totals: BTreeMap<String, Option<f64>>,
    pub(crate) grand_total: Option<f64>,
}

pub(crate) fn result_from_oracle(agg: &str) -> PivotResult {
    let oracle = pivot_result(agg);
    let cells = oracle
        .cells
        .into_iter()
        .map(|(key, value)| (key, Some(value)))
        .collect();
    let row_totals = oracle
        .row_totals
        .into_iter()
        .map(|(key, value)| (key, Some(value)))
        .collect();
    let col_totals = oracle
        .col_totals
        .into_iter()
        .map(|(key, value)| (key, Some(value)))
        .collect();
    PivotResult {
        row_keys: oracle.row_keys,
        col_keys: oracle.col_keys,
        cells,
        row_totals,
        col_totals,
        grand_total: Some(oracle.grand_total),
        ..PivotResult::default()
    }
}

pub(crate) struct RenderedTable {
    pub(crate) rows: Vec<Vec<String>>,
    pub(crate) html: String,
}

fn display_key(value: &str) -> String {
    let joined = value.split('\0').collect::<Vec<_>>().join(" / ");
    if joined.is_empty() {
        "(blank)".into()
    } else {
        joined
    }
}

fn format_value(value: Option<f64>) -> String {
    match value {
        Some(number) => {
            if number.fract().abs() < f64::EPSILON {
                format!("{}", number as i64)
            } else {
                format!("{number}")
            }
        }
        None => String::new(),
    }
}

fn measure_at(value: Option<f64>, index: usize) -> Option<f64> {
    if index == 0 {
        value
    } else {
        None
    }
}

fn measure_label(spec: &Measure) -> String {
    if spec.agg.is_empty() {
        spec.field.clone()
    } else {
        format!("{} ({})", spec.field, spec.agg)
    }
}

pub(crate) fn render_pivot(result: &PivotResult, value_label: &str) -> RenderedTable {
    let specs: Vec<Measure> = match &result.values {
        Some(values) if !values.is_empty() => values.clone(),
        _ => vec![Measure {
            field: value_label.to_string(),
            agg: String::new(),
        }],
    };
    let measure_count = specs.len();
    let has_row_axis = result
        .row_fields
        .as_ref()
        .map_or(true, |fields| !fields.is_empty());
    let has_col_axis = result
        .col_fields
        .as_ref()
        .map_or(!result.col_keys.is_empty(), |fields| !fields.is_empty());
    let row_header = if let Some(label) = &result.row_label {
        label.clone()
    } else if let Some(fields) = &result.row_fields {
        if !fields.is_empty() {
            fields.join(" / ")
        } else if !value_label.is_empty() {
            value_label.to_string()
        } else {
            "Row".to_string()
        }
    } else if !value_label.is_empty() {
        value_label.to_string()
    } else {
        "Row".to_string()
    };
    let cell_value = |row_key: &str, col_key: &str, measure: usize| -> String {
        let key = format!("{row_key}\0{col_key}\0{measure}");
        format_value(result.cells.get(&key).copied().flatten())
    };
    let mut header = vec![row_header];
    if !has_col_axis {
        for spec in &specs {
            header.push(measure_label(spec));
        }
    } else {
        for col_key in &result.col_keys {
            if measure_count == 1 {
                header.push(display_key(col_key));
            } else {
                for spec in &specs {
                    header.push(format!("{} ({})", display_key(col_key), spec.agg));
                }
            }
        }
        if measure_count == 1 {
            header.push("Total".into());
        } else {
            for spec in &specs {
                header.push(format!("Total ({})", spec.agg));
            }
        }
    }
    let mut rows = vec![header];
    if has_row_axis {
        for row_key in &result.row_keys {
            let mut row = vec![display_key(row_key)];
            if !has_col_axis {
                for measure in 0..measure_count {
                    row.push(cell_value(row_key, "", measure));
                }
            } else {
                for col_key in &result.col_keys {
                    for measure in 0..measure_count {
                        row.push(cell_value(row_key, col_key, measure));
                    }
                }
                for measure in 0..measure_count {
                    let total = result
                        .row_totals
                        .get(row_key)
                        .copied()
                        .flatten();
                    row.push(format_value(measure_at(total, measure)));
                }
            }
            rows.push(row);
        }
        let mut total_row = vec!["Total".to_string()];
        if !has_col_axis {
            for measure in 0..measure_count {
                total_row.push(format_value(measure_at(result.grand_total, measure)));
            }
        } else {
            for col_key in &result.col_keys {
                for measure in 0..measure_count {
                    let total = result
                        .col_totals
                        .get(col_key)
                        .copied()
                        .flatten();
                    total_row.push(format_value(measure_at(total, measure)));
                }
            }
            for measure in 0..measure_count {
                total_row
                    .push(format_value(measure_at(result.grand_total, measure)));
            }
        }
        rows.push(total_row);
    } else {
        let mut total_row = vec!["Total".to_string()];
        if !has_col_axis {
            for measure in 0..measure_count {
                total_row.push(format_value(measure_at(result.grand_total, measure)));
            }
        } else {
            for col_key in &result.col_keys {
                for measure in 0..measure_count {
                    let total = result
                        .col_totals
                        .get(col_key)
                        .copied()
                        .flatten();
                    total_row.push(format_value(measure_at(total, measure)));
                }
            }
            for measure in 0..measure_count {
                total_row
                    .push(format_value(measure_at(result.grand_total, measure)));
            }
        }
        rows.push(total_row);
    }
    let mut html = String::from("<table>");
    for row in &rows {
        html.push_str("<tr>");
        for cell in row {
            html.push_str("<td>");
            html.push_str(cell);
            html.push_str("</td>");
        }
        html.push_str("</tr>");
    }
    html.push_str("</table>");
    RenderedTable { rows, html }
}

pub(crate) fn close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{label}: expected {expected}, got {actual}"
    );
}

pub(crate) fn parse_cell(value: &str, label: &str) -> f64 {
    match value.parse::<f64>() {
        Ok(number) => number,
        Err(error) => { assert!(false, "{label}: cannot parse {value:?}: {error}"); loop {} },
    }
}

pub(crate) fn assert_row(actual: &[String], expected: &[&str], label: &str) {
    let actual_refs: Vec<&str> = actual.iter().map(String::as_str).collect();
    assert_eq!(actual_refs, expected, "{label}");
}
