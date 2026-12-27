//! Plan the table edits of one slide (#3268, #4846).
//!
//! Two shapes of edit, two mechanisms:
//!
//! * the grid is the same size (same rows, same columns) — only cells whose text
//!   changed are spliced in place, every other byte of the table stays;
//! * the grid changed — the whole `<a:tblGrid>` and row list are rebuilt from
//!   cloned slots, so an added row borrows its neighbour's `<a:tr>` and cells
//!   and a surviving cell keeps its fill, border and font exactly.
//!
//! A merged/spanned table can add exactly one row at a boundary that does not
//! cross a vertical span: the checked occupancy map is built first, an ordinary
//! row supplies the new cells' styling, and all existing cells are preserved.

use crate::ooxml::plan::{CellEdit, TableCellPlan, TableColumnPlan, TableGridPatch, TableGridPlan, TablePatch, TableRowPlan};
use crate::ooxml::table::TableFrame;
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::alignment::align_entries;
use super::model::{ModelSlide, ModelTable};
use super::source::SourceSlide;
use super::table_merged_grid::plan_merged_grid;

/// A row and a column key separator: a cell never holds it, so two different
/// grids never produce the same key.
pub(super) const SEPARATOR: &str = "\u{1f}";

/// The cell patches and the rebuilt grids of one slide's tables.
#[derive(Debug, Default, PartialEq)]
pub struct PlannedTables {
    pub patches: Vec<TablePatch>,
    pub grids: Vec<TableGridPatch>,
}

/// Plans every table of a slide, or `None` when an edit cannot be written (the
/// warning is already in the report).
pub fn plan_tables(
    index: usize,
    source: &SourceSlide,
    model: &ModelSlide,
    report: &mut PptxPatchReport,
) -> Option<PlannedTables> {
    let mut planned = PlannedTables::default();
    for (table_index, (frame, table)) in source
        .tables
        .iter()
        .zip(model.tables.iter())
        .enumerate()
    {
        if grid_changed(frame, table) {
            if frame.merged {
                let grid = plan_merged_grid(frame, table, index, table_index, report)?;
                planned.grids.push(TableGridPatch {
                    table: table_index,
                    grid,
                });
                continue;
            }
            let grid = plan_grid(frame, table, index, table_index, report)?;
            planned.grids.push(TableGridPatch {
                table: table_index,
                grid,
            });
            continue;
        }
        let cells = plan_cells(frame, table, index, table_index, report)?;
        if !cells.is_empty() {
            planned.patches.push(TablePatch {
                table: table_index,
                cells,
            });
        }
    }
    Some(planned)
}

/// Whether the model holds a different row or column count than the package.
fn grid_changed(frame: &TableFrame, table: &ModelTable) -> bool {
    frame.rows.len() != table.rows.len()
        || declared_columns(frame) != table.rows.iter().map(Vec::len).max().unwrap_or(0)
}

/// Declared grid columns, falling back to the widest row when no `a:tblGrid`
/// could be scanned.
pub(super) fn declared_columns(frame: &TableFrame) -> usize {
    if frame.grid.is_empty() {
        frame.column_count()
    } else {
        frame.grid.len()
    }
}

/// The in-place cell text patch of a table whose grid did not change.
fn plan_cells(
    frame: &TableFrame,
    table: &ModelTable,
    index: usize,
    table_index: usize,
    report: &mut PptxPatchReport,
) -> Option<Vec<CellEdit>> {
    let mut cells = Vec::new();
    for (row_index, (source_row, model_row)) in
        frame.rows.iter().zip(table.rows.iter()).enumerate()
    {
        for (column_index, (cell, text)) in source_row.iter().zip(model_row.iter()).enumerate() {
            if cell.text.trim() == text.trim() {
                report.preserve_paragraph();
                continue;
            }
            if !cell.has_run {
                report.warn(PptxPatchWarning::TableCellUnanchored {
                    slide: index,
                    table: table_index,
                    row: row_index,
                    column: column_index,
                });
                return None;
            }
            report.reemit_paragraph();
            cells.push(CellEdit {
                row: row_index,
                column: column_index,
                text: text.clone(),
            });
        }
    }
    Some(cells)
}

/// The rebuilt grid of a table whose row or column count changed.
fn plan_grid(
    frame: &TableFrame,
    table: &ModelTable,
    index: usize,
    table_index: usize,
    report: &mut PptxPatchReport,
) -> Option<TableGridPlan> {
    let model_columns = table.rows.iter().map(Vec::len).max().unwrap_or(0);
    let source_columns = declared_columns(frame);
    // A ragged grid or an empty table has no slot to clone from: refuse instead
    // of writing a table whose cells would land in the wrong place.
    if model_columns == 0
        || source_columns == 0
        || table.rows.iter().any(|row| row.len() != model_columns)
    {
        report.warn(PptxPatchWarning::TableStructureChanged {
            slide: index,
            table: table_index,
        });
        return None;
    }

    let (row_map, _removed) = align_entries(&row_keys(frame), &model_row_keys(table));

    // Columns are positional: the model holds no column identity, so column `c`
    // reuses package column `c` and a column past the package's count is new (it
    // clones its neighbour's width and cell styling).
    let columns: Vec<TableColumnPlan> = (0..model_columns)
        .map(|column| TableColumnPlan {
            source: (column < source_columns).then_some(column),
        })
        .collect();

    let mut rows = Vec::with_capacity(table.rows.len());
    for (row_index, model_row) in table.rows.iter().enumerate() {
        let template_row = nearest(&row_map, row_index);
        if template_row >= frame.rows.len() {
            report.warn(PptxPatchWarning::TableStructureChanged {
                slide: index,
                table: table_index,
            });
            return None;
        }
        let mut cells = Vec::with_capacity(model_row.len());
        for (column_index, text) in model_row.iter().enumerate() {
            let template_column = column_index.min(source_columns.saturating_sub(1));
            let Some(cell) = frame
                .rows
                .get(template_row)
                .and_then(|row| row.get(template_column))
            else {
                report.warn(PptxPatchWarning::TableStructureChanged {
                    slide: index,
                    table: table_index,
                });
                return None;
            };
            if !text.trim().is_empty() && !cell.has_run {
                report.warn(PptxPatchWarning::TableCellUnanchored {
                    slide: index,
                    table: table_index,
                    row: row_index,
                    column: column_index,
                });
                return None;
            }
            if cell.text.trim() == text.trim() {
                report.preserve_paragraph();
            } else {
                report.reemit_paragraph();
            }
            cells.push(TableCellPlan {
                template_row,
                template_column,
                text: text.clone(),
                fresh: false,
            });
        }
        rows.push(TableRowPlan { template_row, cells });
    }

    Some(TableGridPlan { columns, rows })
}

/// The source slot a new entry clones: its nearest preceding neighbour, else
/// the nearest following one, else the first source slot. A new row/column
/// therefore copies the height/width and cell styling of the one it was typed
/// next to.
fn nearest(map: &[Option<usize>], index: usize) -> usize {
    map.get(..index)
        .unwrap_or_default()
        .iter()
        .rev()
        .flatten()
        .copied()
        .next()
        .or_else(|| {
            map.get(index.saturating_add(1)..)
                .unwrap_or_default()
                .iter()
                .flatten()
                .copied()
                .next()
        })
        .unwrap_or_default()
}

/// One key per package row: its cell texts in order.
fn row_keys(frame: &TableFrame) -> Vec<String> {
    frame
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| cell.text.trim())
                .collect::<Vec<_>>()
                .join(SEPARATOR)
        })
        .collect()
}

/// One key per model row.
pub(super) fn model_row_keys(table: &ModelTable) -> Vec<String> {
    table
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|text| text.trim())
                .collect::<Vec<_>>()
                .join(SEPARATOR)
        })
        .collect()
}
