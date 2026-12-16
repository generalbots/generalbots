use super::sheet_sort_types::{Cell, Payload};
use regex::Regex;
use std::collections::BTreeMap;

fn sort_key(cell: Option<&Cell>) -> (i32, Option<f64>, String) {
    let text = cell
        .and_then(|cell| cell.value.as_ref().map(|value| value.text()))
        .unwrap_or_default();
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return (3, None, text);
    }
    let numeric = Regex::new(r"^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$")
        .ok()
        .filter(|re| re.is_match(trimmed))
        .and_then(|_| trimmed.parse::<f64>().ok());
    match numeric {
        Some(number) => (1, Some(number), text),
        None => (2, None, text),
    }
}

pub fn compare_cells(a: Option<&Cell>, b: Option<&Cell>) -> std::cmp::Ordering {
    let (rank_a, number_a, text_a) = sort_key(a);
    let (rank_b, number_b, text_b) = sort_key(b);
    if rank_a != rank_b {
        return rank_a.cmp(&rank_b);
    }
    if let (Some(a), Some(b)) = (number_a, number_b) {
        if a != b {
            return a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal);
        }
    }
    text_a.cmp(&text_b)
}

pub fn relocate_formula(formula: &str, dr: i32) -> String {
    let re = match Regex::new(r"(\$?)([A-Z]+)(\$?)(\d+)") {
        Ok(re) => re,
        Err(_) => return formula.to_string(),
    };
    re.replace_all(formula, |caps: &regex::Captures<'_>| {
        let whole = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        let c1 = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        if c1 == "$" {
            return whole.to_string();
        }
        let letters = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let c2 = caps.get(3).map(|m| m.as_str()).unwrap_or("");
        let digits = caps.get(4).and_then(|m| m.as_str().parse::<i32>().ok()).unwrap_or(1);
        let row = (digits + dr).max(1);
        format!("{c1}{letters}{c2}{row}")
    })
    .to_string()
}

struct SortedRow {
    cells: Vec<Option<Cell>>,
    source_row: i32,
}

pub fn sort_records(
    cells: &BTreeMap<(i32, i32), Cell>,
    payload: &Payload,
) -> BTreeMap<(i32, i32), Cell> {
    let mut rows = Vec::new();
    for row in payload.start_row..=payload.end_row {
        let mut values = Vec::new();
        for col in payload.start_col..=payload.end_col {
            values.push(cells.get(&(row, col)).cloned());
        }
        rows.push(SortedRow {
            cells: values,
            source_row: row,
        });
    }
    let sort_index = (payload.sort_col - payload.start_col) as usize;
    let mut decorated: Vec<(usize, SortedRow)> =
        rows.into_iter().enumerate().map(|(index, row)| (index, row)).collect();
    decorated.sort_by(|(ia, a), (ib, b)| {
        let key = compare_cells(
            a.cells[sort_index].as_ref(),
            b.cells[sort_index].as_ref(),
        );
        let ordered = if key == std::cmp::Ordering::Equal {
            std::cmp::Ordering::Equal
        } else if payload.ascending {
            key
        } else {
            key.reverse()
        };
        if ordered == std::cmp::Ordering::Equal {
            ia.cmp(ib)
        } else {
            ordered
        }
    });
    let mut out = cells.clone();
    for (offset, (_, row)) in decorated.into_iter().enumerate() {
        let target_row = payload.start_row + offset as i32;
        let dr = target_row - row.source_row;
        for (col_offset, cell) in row.cells.into_iter().enumerate() {
            let key = (target_row, payload.start_col + col_offset as i32);
            match cell {
                None => {
                    out.remove(&key);
                }
                Some(mut moved) => {
                    if let Some(formula) = &moved.formula {
                        moved.formula = Some(relocate_formula(formula, dr));
                    }
                    out.insert(key, moved);
                }
            }
        }
    }
    out
}

pub fn record_at(cells: &BTreeMap<(i32, i32), Cell>, row: i32) -> String {
    let invoice = cells
        .get(&(row, 0))
        .and_then(|cell| cell.value.as_ref())
        .map(|value| value.text())
        .unwrap_or_default();
    let amount = cells
        .get(&(row, 1))
        .and_then(|cell| cell.value.as_ref())
        .map(|value| value.text())
        .unwrap_or_default();
    let vat_cell = cells.get(&(row, 2));
    let vat = vat_cell
        .and_then(|cell| cell.value.as_ref())
        .map(|value| value.text())
        .unwrap_or_default();
    let formula = vat_cell
        .and_then(|cell| cell.formula.clone())
        .unwrap_or_default();
    format!("{invoice}|{amount}|{vat}|{formula}")
}

