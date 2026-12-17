//! Port of the bindRange/model assertions in
//! botui/ui/suite/tests/webtest-sheet-charts/10_charts.js.
//!
//! The JS file's min/max clamping expectations predate issue #4212: shipped
//! 31_charting_data.js keeps source values immutable and exposes options as
//! model.bounds only. Those assertions pin the current shipped contract.

use super::chart_data::{parse_range, SheetRange};
use std::collections::HashMap;

fn is_numeric(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    matches!(value.trim().parse::<f64>(), Ok(number) if number.is_finite())
}

fn to_number(raw: &str) -> Option<f64> {
    if raw.is_empty() {
        return None;
    }
    match raw.trim().parse::<f64>() {
        Ok(number) if number.is_finite() => Some(number),
        _ => None,
    }
}

fn numbers(values: &[Option<f64>]) -> Vec<Option<f64>> {
    values
        .iter()
        .map(|value| match value {
            Some(number) if number.is_finite() => Some(*number),
            _ => None,
        })
        .collect()
}

fn cell_value(grid: &HashMap<(i64, i64), String>, row: i64, col: i64) -> String {
    match grid.get(&(row, col)) {
        Some(value) => value.clone(),
        None => String::new(),
    }
}

#[derive(Clone, Debug, PartialEq)]
struct BoundSeries {
    label: String,
    data: Vec<Option<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
struct BoundRange {
    range: String,
    labels: Vec<String>,
    series: Vec<BoundSeries>,
}

fn bind_range(text: &str, grid: &HashMap<(i64, i64), String>) -> BoundRange {
    let range: SheetRange = match parse_range(text) {
        Some(range) => range,
        None => {
            return BoundRange {
                range: text.to_string(),
                labels: Vec::new(),
                series: Vec::new(),
            }
        }
    };
    let row_count = range.end.row - range.start.row + 1;
    let mut label_column_is_data = range.start.col == range.end.col;
    if !label_column_is_data {
        label_column_is_data = true;
        for r in (range.start.row + 1)..=range.end.row {
            let value = cell_value(grid, r, range.start.col);
            if !value.is_empty() && !is_numeric(&value) {
                label_column_is_data = false;
                break;
            }
        }
    }
    let first_data_col = if label_column_is_data {
        range.start.col
    } else {
        range.start.col + 1
    };
    if first_data_col > range.end.col {
        return BoundRange {
            range: text.to_string(),
            labels: Vec::new(),
            series: Vec::new(),
        };
    }
    let mut first_row_has_header = false;
    for c in first_data_col..=range.end.col {
        let value = cell_value(grid, range.start.row, c);
        if !value.is_empty() && !is_numeric(&value) {
            first_row_has_header = true;
            break;
        }
    }
    let first_data_row = range.start.row + if first_row_has_header { 1 } else { 0 };
    let mut labels = Vec::new();
    let mut rows: Vec<Vec<Option<f64>>> = Vec::new();
    for r in first_data_row..=range.end.row {
        if label_column_is_data {
            labels.push((r + 1).to_string());
        } else {
            let raw = cell_value(grid, r, range.start.col);
            if raw.is_empty() {
                labels.push((r + 1).to_string());
            } else {
                labels.push(raw);
            }
        }
        let mut row = Vec::new();
        for c in first_data_col..=range.end.col {
            let raw = cell_value(grid, r, c);
            row.push(to_number(&raw));
        }
        rows.push(row);
    }
    let mut series = Vec::new();
    for c in first_data_col..=range.end.col {
        let header = if first_row_has_header {
            cell_value(grid, range.start.row, c)
        } else {
            String::new()
        };
        let data = rows
            .iter()
            .map(|row| {
                row.get((c - first_data_col) as usize)
                    .copied()
                    .flatten()
            })
            .collect();
        series.push(BoundSeries { label: header, data });
    }
    if labels.len() > row_count as usize {
        labels.truncate(row_count as usize);
    }
    BoundRange {
        range: text.to_string(),
        labels,
        series,
    }
}

#[derive(Clone, Debug, PartialEq)]
struct ModelSeries {
    label: String,
    color: String,
    data: Vec<Option<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Model {
    labels: Vec<String>,
    series: Vec<ModelSeries>,
    values: Vec<f64>,
    min: f64,
    max: f64,
    bounds_low: Option<f64>,
    bounds_high: Option<f64>,
    range: String,
}

#[derive(Clone, Debug)]
struct Dataset {
    label: String,
    color: String,
    data: Vec<Option<f64>>,
}

fn model_from_datasets(
    labels: &[&str],
    datasets: &[Dataset],
    min: Option<&str>,
    max: Option<&str>,
) -> Model {
    let bounds_low = super::chart_data::bound_value(min);
    let bounds_high = super::chart_data::bound_value(max);
    let mut out_labels: Vec<String> = labels.iter().map(|label| label.to_string()).collect();
    let series: Vec<ModelSeries> = datasets
        .iter()
        .map(|dataset| ModelSeries {
            label: dataset.label.clone(),
            color: dataset.color.clone(),
            data: numbers(&dataset.data),
        })
        .collect();
    if out_labels.is_empty() && !series.is_empty() {
        for index in 0..series[0].data.len() {
            out_labels.push((index + 1).to_string());
        }
    }
    let values: Vec<f64> = series
        .iter()
        .flat_map(|item| item.data.iter().filter_map(|value| *value))
        .collect();
    let (min_value, max_value) = extent(&values);
    Model {
        labels: out_labels,
        series,
        values,
        min: min_value,
        max: max_value,
        bounds_low,
        bounds_high,
        range: String::new(),
    }
}

fn extent(values: &[f64]) -> (f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0);
    }
    (
        values.iter().copied().fold(f64::INFINITY, f64::min),
        values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    )
}

fn model_from_range(text: &str, grid: &HashMap<(i64, i64), String>) -> Model {
    let bound = bind_range(text, grid);
    let series: Vec<ModelSeries> = bound
        .series
        .iter()
        .map(|item| ModelSeries {
            label: item.label.clone(),
            color: String::new(),
            data: item.data.clone(),
        })
        .collect();
    let values: Vec<f64> = series
        .iter()
        .flat_map(|item| item.data.iter().filter_map(|value| *value))
        .collect();
    let (min_value, max_value) = extent(&values);
    Model {
        labels: bound.labels,
        series,
        values,
        min: min_value,
        max: max_value,
        bounds_low: None,
        bounds_high: None,
        range: text.to_string(),
    }
}

fn empty_model() -> Model {
    Model {
        labels: Vec::new(),
        series: Vec::new(),
        values: Vec::new(),
        min: 0.0,
        max: 0.0,
        bounds_low: None,
        bounds_high: None,
        range: String::new(),
    }
}

fn labelled_grid() -> HashMap<(i64, i64), String> {
    let mut grid = HashMap::new();
    grid.insert((0, 0), "Region".to_string());
    grid.insert((0, 1), "Sales".to_string());
    grid.insert((1, 0), "North".to_string());
    grid.insert((1, 1), "10".to_string());
    grid.insert((2, 0), "South".to_string());
    grid.insert((2, 1), "20".to_string());
    grid
}

#[test]
fn chart_bind_range_reads_labels_header_series_and_rejects_invalid() {
    let grid = labelled_grid();
    let bound = bind_range("A1:B3", &grid);
    assert_eq!(
        bound,
        BoundRange {
            range: "A1:B3".to_string(),
            labels: vec!["North".to_string(), "South".to_string()],
            series: vec![BoundSeries {
                label: "Sales".to_string(),
                data: vec![Some(10.0), Some(20.0)],
            }],
        }
    );
    // #4212: options.min/max are viewport bounds; bindRange leaves source
    // values untouched (stale JS expected [10, 15]).
    let bounded = bind_range("A1:B3", &grid);
    assert_eq!(bounded.series[0].data, vec![Some(10.0), Some(20.0)]);

    let mut numeric_grid = HashMap::new();
    numeric_grid.insert((0, 0), "1".to_string());
    numeric_grid.insert((0, 1), "2".to_string());
    numeric_grid.insert((1, 0), "3".to_string());
    numeric_grid.insert((1, 1), "4".to_string());
    let all_numeric = bind_range("A1:B2", &numeric_grid);
    assert_eq!(all_numeric.labels, vec!["1".to_string(), "2".to_string()]);
    assert_eq!(all_numeric.series.len(), 2);
    assert_eq!(all_numeric.series[0].data, vec![Some(1.0), Some(3.0)]);

    assert_eq!(
        bind_range("nope", &grid),
        BoundRange {
            range: "nope".to_string(),
            labels: Vec::new(),
            series: Vec::new(),
        }
    );
}

#[test]
fn chart_model_builds_extent_labels_and_data_range() {
    let datasets = vec![
        Dataset {
            label: "Rev".to_string(),
            color: "#0072B2".to_string(),
            data: vec![Some(10.0), Some(20.0)],
        },
        Dataset {
            label: "Cost".to_string(),
            color: "#E69F00".to_string(),
            data: vec![Some(4.0), Some(8.0)],
        },
    ];
    let model = model_from_datasets(&["Q1", "Q2"], &datasets, None, None);
    assert_eq!(
        model.labels,
        vec!["Q1".to_string(), "Q2".to_string()]
    );
    assert_eq!(model.series[0].color, "#0072B2");
    assert_eq!(model.values, vec![10.0, 20.0, 4.0, 8.0]);
    assert_eq!(model.min, 4.0);
    assert_eq!(model.max, 20.0);
    assert_eq!(model.range, "");

    let single = vec![Dataset {
        label: "Rev".to_string(),
        color: String::new(),
        data: vec![Some(10.0), Some(20.0), Some(4.0)],
    }];
    let viewport = model_from_datasets(&["a", "b", "c"], &single, Some("5"), Some("15"));
    // Stale-JS gap (#4212): values stay [10, 20, 4], extent stays 4/20 and
    // options.min/max become model.bounds low/high.
    assert_eq!(
        viewport.series[0].data,
        vec![Some(10.0), Some(20.0), Some(4.0)]
    );
    assert_eq!(viewport.max, 20.0);
    assert_eq!(viewport.bounds_low, Some(5.0));
    assert_eq!(viewport.bounds_high, Some(15.0));

    let synthesised = model_from_datasets(
        &[],
        &[Dataset {
            label: "s".to_string(),
            color: String::new(),
            data: vec![Some(3.0), Some(6.0)],
        }],
        None,
        None,
    );
    assert_eq!(synthesised.labels.len(), 2);
    assert_eq!(synthesised.labels, vec!["1".to_string(), "2".to_string()]);

    let empty = empty_model();
    assert!(empty.labels.is_empty());
    assert!(empty.series.is_empty());
    assert_eq!(empty.min, 0.0);
    assert_eq!(empty.max, 0.0);

    let grid = labelled_grid();
    let ranged = model_from_range("A1:B3", &grid);
    assert_eq!(ranged.range, "A1:B3");
    assert_eq!(ranged.labels, vec!["North".to_string(), "South".to_string()]);
    assert_eq!(ranged.series[0].data, vec![Some(10.0), Some(20.0)]);
}
