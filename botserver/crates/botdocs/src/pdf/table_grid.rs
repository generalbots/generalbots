//! Table grid resolution and proportional column sizing (#4209).

use super::table::{Table, TableCell};
use super::table_cells::MIN_COLUMN;

/// Upper bound for colspan/rowspan, keeping pathological HTML bounded.
pub(crate) const MAX_SPAN: usize = 64;

/// One cell resolved to a column position in the table grid.
pub(crate) struct PlacedCell<'a> {
    pub(crate) cell: &'a TableCell,
    pub(crate) column: usize,
    pub(crate) colspan: usize,
}

/// Resolved grid: one entry per row with each cell's starting column/span.
pub(crate) struct Grid<'a> {
    pub(crate) columns: usize,
    pub(crate) rows: Vec<Vec<PlacedCell<'a>>>,
}

/// Places cells on the grid, skipping columns occupied by a `rowspan` from a
/// previous row so every cell keeps its authored column geometry.
pub(crate) fn grid(table: &Table) -> Grid<'_> {
    let row_count = table.rows.len();
    let mut occupied: Vec<Vec<bool>> = vec![Vec::new(); row_count];
    let mut rows: Vec<Vec<PlacedCell<'_>>> = Vec::with_capacity(row_count);
    let mut columns = 0usize;

    for (row_index, row) in table.rows.iter().enumerate() {
        let mut column = 0usize;
        let mut placed = Vec::with_capacity(row.cells.len());
        for cell in &row.cells {
            let colspan = cell.colspan.clamp(1, MAX_SPAN);
            let rowspan = cell.rowspan.clamp(1, MAX_SPAN);
            loop {
                let blocked = occupied.get(row_index).is_some_and(|occupied_row| {
                    (column..column.saturating_add(colspan))
                        .any(|slot| occupied_row.get(slot).copied().unwrap_or(false))
                });
                if !blocked {
                    break;
                }
                column += 1;
            }
            let end_column = column.saturating_add(colspan);
            let end_row = row_index.saturating_add(rowspan).min(row_count);
            for covered_row in occupied.iter_mut().take(end_row).skip(row_index) {
                if covered_row.len() < end_column {
                    covered_row.resize(end_column, false);
                }
                for covered_column in &mut covered_row[column..end_column] {
                    *covered_column = true;
                }
            }
            placed.push(PlacedCell {
                cell,
                column,
                colspan,
            });
            column = end_column;
            columns = columns.max(column);
        }
        if let Some(occupied_row) = occupied.get(row_index) {
            columns = columns.max(occupied_row.len());
        }
        rows.push(placed);
    }

    Grid { columns, rows }
}

/// Column widths in points, proportional to the widest cell of each column.
pub(crate) fn column_widths(table: &Table, total: f32) -> Vec<f32> {
    let layout = grid(table);
    let columns = layout.columns.max(1);
    let mut weights = vec![1.0_f32; columns];
    for row in &layout.rows {
        for placed in row {
            let span = placed.colspan.max(1) as f32;
            let chars = placed.cell.text.chars().count() as f32;
            let weight = (chars / span).clamp(4.0, 32.0);
            let end = placed
                .column
                .saturating_add(placed.colspan)
                .min(columns);
            for slot in weights.iter_mut().take(end).skip(placed.column) {
                *slot = slot.max(weight);
            }
        }
    }
    let minimum = MIN_COLUMN.min(total / columns as f32);
    let remaining = (total - minimum * columns as f32).max(0.0);
    let sum: f32 = weights.iter().sum::<f32>().max(1.0);
    weights
        .iter()
        .map(|weight| minimum + remaining * weight / sum)
        .collect()
}
