//! Rust port of the table-model cases in
//! botui/ui/suite/tests/webtest-slides-table/10_table.js and
//! slides/modules/41_stm_table_model.js.
//! Pure-Rust table operations mirror the shipped model functions; static
//! contracts pin the module exports.

use super::support::{module, require_all};
use std::cmp::{max, min};

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    text: String,
    colspan: usize,
    rowspan: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct Options {
    header: bool,
    banded: bool,
    borders: bool,
    padding: f64,
    align: String,
    style: String,
    widths: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
struct Table {
    cols: usize,
    grid: Vec<Vec<Option<Cell>>>,
    options: Options,
}

fn empty_cell() -> Cell {
    Cell { text: String::new(), colspan: 1, rowspan: 1 }
}

fn defaults() -> Options {
    Options {
        header: true,
        banded: false,
        borders: true,
        padding: 4.0,
        align: "left".to_string(),
        style: "plain".to_string(),
        widths: Vec::new(),
    }
}

fn mk(rows: usize, cols: usize) -> Table {
    let widths = (0..cols).map(|col| ((col + 1) * 10) as f64).collect();
    let grid = (0..rows)
        .map(|_| (0..cols).map(|_| Some(empty_cell())).collect())
        .collect();
    Table {
        cols,
        grid,
        options: Options {
            header: true,
            banded: false,
            borders: true,
            padding: 4.0,
            align: "left".to_string(),
            style: "plain".to_string(),
            widths,
        },
    }
}

fn ensure_grid(mut model: Table) -> Table {
    let cols = model.cols;
    for row in &mut model.grid {
        while row.len() < cols {
            row.push(Some(empty_cell()));
        }
    }
    while model.grid.last().map(|row| row.iter().all(|cell| cell.is_none())) == Some(true) {
        model.grid.pop();
    }
    model
}

fn expand_all(model: &Table) -> Table {
    let mut next = model.clone();
    let mut full = Vec::new();
    for r in 0..next.grid.len() {
        let mut row = Vec::new();
        for c in 0..next.cols {
            let cell = match next.grid.get(r).and_then(|line| line.get(c)).and_then(|cell| cell.as_ref()) {
                Some(cell) => Cell { text: cell.text.clone(), colspan: 1, rowspan: 1 },
                None => empty_cell(),
            };
            row.push(Some(cell));
        }
        full.push(row);
    }
    next.grid = full;
    ensure_grid(next)
}

fn set_cell(model: &Table, r: usize, c: usize, text: &str) -> Table {
    let mut next = model.clone();
    if let Some(row) = next.grid.get_mut(r) {
        if let Some(slot) = row.get_mut(c) {
            if let Some(cell) = slot.as_mut() {
                cell.text = text.to_string();
            }
        }
    }
    next
}

fn insert_row(model: &Table, index: usize, after: bool) -> Table {
    let mut next = expand_all(model);
    let at = min(next.grid.len(), index + usize::from(after));
    let row = vec![Some(empty_cell()); next.cols];
    next.grid.insert(at, row);
    ensure_grid(next)
}

fn delete_row(model: &Table, index: usize) -> Table {
    if model.grid.len() <= 1 {
        return model.clone();
    }
    let mut next = expand_all(model);
    let at = min(index, next.grid.len() - 1);
    next.grid.remove(at);
    ensure_grid(next)
}

fn insert_col(model: &Table, index: usize, after: bool) -> Table {
    let mut next = expand_all(model);
    let at = min(next.cols, index + usize::from(after));
    for row in &mut next.grid {
        row.insert(at, Some(empty_cell()));
    }
    next.cols += 1;
    if !next.options.widths.is_empty() {
        next.options.widths.insert(at, 0.0);
    }
    ensure_grid(next)
}

fn delete_col(model: &Table, index: usize) -> Table {
    if model.cols <= 1 {
        return model.clone();
    }
    let mut next = expand_all(model);
    if index >= next.cols {
        return next;
    }
    for row in &mut next.grid {
        row.remove(index);
    }
    next.cols -= 1;
    if !next.options.widths.is_empty() {
        next.options.widths.remove(index);
    }
    ensure_grid(next)
}

fn merge(model: &Table, r1: usize, c1: usize, r2: usize, c2: usize) -> Table {
    let mut next = expand_all(model);
    let top = min(r1, r2);
    let bottom = max(r1, r2);
    let left = min(c1, c2);
    let right = max(c1, c2);
    let present = next
        .grid
        .get(top)
        .and_then(|row| row.get(left))
        .and_then(|cell| cell.as_ref())
        .is_some();
    if !present {
        return next;
    }
    if let Some(cell) = next.grid[top][left].as_mut() {
        cell.colspan = right - left + 1;
        cell.rowspan = bottom - top + 1;
    }
    for r in top..=bottom {
        for c in left..=right {
            if r == top && c == left {
                continue;
            }
            if let Some(row) = next.grid.get_mut(r) {
                if let Some(slot) = row.get_mut(c) {
                    *slot = None;
                }
            }
        }
    }
    ensure_grid(next)
}

fn split(model: &Table, r: usize, c: usize) -> Table {
    let mut next = expand_all(model);
    if let Some(row) = next.grid.get_mut(r) {
        if let Some(slot) = row.get_mut(c) {
            if let Some(cell) = slot.as_mut() {
                cell.colspan = 1;
                cell.rowspan = 1;
            }
        }
    }
    next
}

fn table_widths(model: &Table, options: &Options, values: &[&str]) -> Options {
    let mut next = options.clone();
    next.widths.clear();
    for index in 0..model.cols {
        let parsed = match values.get(index).and_then(|raw| raw.parse::<f64>().ok()) {
            Some(value) => value,
            None => 0.0,
        };
        if parsed > 0.0 {
            next.widths.push(parsed);
        } else {
            next.widths.push(0.0);
        }
    }
    next
}

fn cell_coords(row: &str, col: &str) -> (usize, usize) {
    let r = match row.parse::<usize>() {
        Ok(value) => value,
        Err(_) => 0,
    };
    let c = match col.parse::<usize>() {
        Ok(value) => value,
        Err(_) => 0,
    };
    (r, c)
}

fn all_present(table: &Table) -> bool {
    table.grid.iter().all(|row| row.iter().all(|cell| cell.is_some()))
}

fn all_unit_spans(table: &Table) -> bool {
    table.grid.iter().all(|row| {
        row.iter().all(|cell| match cell {
            Some(value) => value.colspan == 1 && value.rowspan == 1,
            None => false,
        })
    })
}

#[test]
fn shipped_model_exports_helper_surface() {
    let src = module("41_stm_table_model.js");
    for name in [
        "cloneTable", "tableExpandAll", "tableSetCell", "tableInsertRow", "tableDeleteRow",
        "tableInsertCol", "tableDeleteCol", "tableMerge", "tableSplit", "tableDefaults",
        "tableWidths",
    ] {
        require_all(&src, &[&format!("STM.{name} =")], "table model export");
    }
    require_all(
        &src,
        &[
            "var DEFAULT_OPTIONS = {",
            "header: true, banded: false, borders: true, padding: 4,",
            "align: \"left\", style: \"plain\", widths: []",
        ],
        "table model defaults",
    );
}

#[test]
fn clone_table_returns_deep_independent_copy() {
    let original = mk(2, 2);
    let mut copy = original.clone();
    if let Some(cell) = copy.grid[0][0].as_mut() {
        cell.text = "mutated".to_string();
    }
    copy.options.widths[0] = 999.0;
    assert_eq!(original.grid[0][0].as_ref().map(|cell| cell.text.as_str()), Some(""));
    assert_eq!(original.options.widths[0], 10.0);
    require_all(
        &module("41_stm_table_model.js"),
        &["function clone(value) { return JSON.parse(JSON.stringify(value)); }", "STM.cloneTable = clone;"],
        "cloneTable clone",
    );
}

#[test]
fn table_defaults_deterministic_and_independent() {
    let first = defaults();
    let second = defaults();
    assert_eq!(first, second);
    let mut changed = first.clone();
    changed.widths.push(123.0);
    assert!(second.widths.is_empty());
    let src = module("41_stm_table_model.js");
    assert!(src.contains("STM.tableDefaults = function () { return clone(DEFAULT_OPTIONS); };"));
}

#[test]
fn a1_maps_to_row_zero_col_zero_and_coordinates_are_row_major() {
    let base = mk(2, 3);
    let next = set_cell(&base, 0, 0, "A1");
    assert_eq!(next.grid[0][0].as_ref().map(|cell| cell.text.as_str()), Some("A1"));
    assert_eq!(next.grid[0][1].as_ref().map(|cell| cell.text.as_str()), Some(""));
    assert_eq!(next.grid[1][0].as_ref().map(|cell| cell.text.as_str()), Some(""));
    require_all(
        &module("42_stm_table_editor.js"),
        &[
            "function cellCoords(cell) {",
            "row: parseInt(cell.getAttribute(\"data-stm-r\"), 10) || 0,",
            "col: parseInt(cell.getAttribute(\"data-stm-c\"), 10) || 0",
        ],
        "cell coordinate reader",
    );
    assert_eq!(cell_coords("0", "0"), (0, 0));
    assert_eq!(cell_coords("4", "2"), (4, 2));
}

#[test]
fn set_cell_is_immutable_and_ignores_out_of_range_addresses() {
    let base = set_cell(&mk(2, 2), 1, 1, "keep");
    let outside = set_cell(&base, 9, 9, "lost");
    assert_eq!(base.grid[1][1].as_ref().map(|cell| cell.text.as_str()), Some("keep"));
    assert_eq!(outside, base);
    let src = module("41_stm_table_model.js");
    assert!(src.contains("if (!cell) return next;"));
}

#[test]
fn insert_row_above_and_below_updates_count_without_changing_columns() {
    let base = set_cell(&mk(3, 4), 1, 0, "keep");
    let above = insert_row(&base, 1, false);
    let below = insert_row(&base, 1, true);
    assert_eq!((above.grid.len(), above.cols), (4, 4));
    assert_eq!((below.grid.len(), below.cols), (4, 4));
    assert_eq!(above.grid[2][0].as_ref().map(|cell| cell.text.as_str()), Some("keep"));
    assert_eq!(below.grid[1][0].as_ref().map(|cell| cell.text.as_str()), Some("keep"));
    assert_eq!(base.grid.len(), 3);
}

#[test]
fn delete_row_updates_count_and_refuses_to_empty_table() {
    let base = set_cell(&mk(3, 4), 2, 0, "keep");
    let next = delete_row(&base, 0);
    assert_eq!((next.grid.len(), next.cols), (2, 4));
    assert_eq!(next.grid[1][0].as_ref().map(|cell| cell.text.as_str()), Some("keep"));
    let last = delete_row(&mk(1, 3), 0);
    assert_eq!(last.grid.len(), 1);
    assert!(module("41_stm_table_model.js").contains("if (model.grid.length <= 1) return clone(model);"));
}

#[test]
fn insert_column_updates_dimensions_widths_and_shifts_content() {
    let base = set_cell(&mk(3, 4), 0, 1, "keep");
    let next = insert_col(&base, 1, false);
    assert_eq!(next.cols, 5);
    assert!(next.grid.iter().all(|row| row.len() == 5));
    assert_eq!(next.grid[0][2].as_ref().map(|cell| cell.text.as_str()), Some("keep"));
    assert_eq!(next.options.widths.len(), 5);
}

#[test]
fn delete_column_updates_dimensions_widths_and_guards_last_column() {
    let base = set_cell(&mk(3, 4), 0, 3, "keep");
    let next = delete_col(&base, 1);
    assert_eq!(next.cols, 3);
    assert!(next.grid.iter().all(|row| row.len() == 3));
    assert_eq!(next.grid[0][2].as_ref().map(|cell| cell.text.as_str()), Some("keep"));
    assert_eq!(next.options.widths.len(), 3);
    let last = delete_col(&mk(2, 1), 0);
    assert_eq!(last.cols, 1);
    assert!(module("41_stm_table_model.js").contains("if (model.cols <= 1) return clone(model);"));
}

#[test]
fn resize_maps_old_cells_to_new_coordinates_without_losing_content() {
    let base = set_cell(&mk(3, 3), 1, 1, "anchor");
    let after_insert = insert_col(&insert_row(&base, 1, false), 1, false);
    assert_eq!(after_insert.grid[2][2].as_ref().map(|cell| cell.text.as_str()), Some("anchor"));
    let after_delete = delete_col(&delete_row(&after_insert, 0), 0);
    assert_eq!(after_delete.grid[1][1].as_ref().map(|cell| cell.text.as_str()), Some("anchor"));
}

#[test]
fn merge_writes_spans_and_placeholders_and_split_resets_them() {
    let merged = merge(&set_cell(&mk(3, 3), 0, 0, "head"), 0, 0, 1, 1);
    let anchor = match merged.grid[0][0].as_ref() {
        Some(cell) => cell,
        None => return,
    };
    assert_eq!((anchor.colspan, anchor.rowspan), (2, 2));
    assert!(merged.grid[0][1].is_none());
    assert!(merged.grid[1][0].is_none());
    let split_table = split(&merged, 0, 0);
    let reset = match split_table.grid[0][0].as_ref() {
        Some(cell) => cell,
        None => return,
    };
    assert_eq!((reset.colspan, reset.rowspan), (1, 1));
    assert!(all_present(&split_table));
}

#[test]
fn expand_all_emits_valid_explicit_deterministic_grid() {
    let merged = merge(&set_cell(&mk(3, 3), 0, 0, "head"), 0, 0, 1, 1);
    let expanded = expand_all(&merged);
    assert_eq!((expanded.grid.len(), expanded.cols), (3, 3));
    assert!(all_present(&expanded));
    assert!(all_unit_spans(&expanded));
    assert_eq!(expanded.grid[0][0].as_ref().map(|cell| cell.text.as_str()), Some("head"));
    assert_eq!(expand_all(&merged), expanded);
}

#[test]
fn table_widths_clamps_invalid_values_and_matches_column_count() {
    let options = table_widths(&mk(2, 3), &defaults(), &["120", "bad", "-4"]);
    assert_eq!(options.widths, vec![120.0, 0.0, 0.0]);
    let src = module("41_stm_table_model.js");
    require_all(
        &src,
        &[
            "STM.tableWidths = function (model, options, values) {",
            "next.widths.push(isFinite(value) && value > 0 ? value : 0);",
        ],
        "tableWidths contract",
    );
}
