//! Server-side merged-table row insertion planning (#4846): parses source
//! cells into span descriptors, runs the shared occupancy planner, builds the
//! rebuild plan from preserved cells and a cloned ordinary template row, and
//! verifies the written package by reparsing it.

use crate::ooxml::plan::{TableCellPlan, TableColumnPlan, TableGridPlan, TableRowPlan};
use crate::ooxml::table::{TableCellText, TableFrame};
use crate::types::{PptxPatchReport, PptxPatchWarning};

use super::alignment::align_entries;
use super::model::ModelTable;
use super::table_merged::{
    build_table_occupancy, plan_merged_row_insert, GridOwner, TableSpanCell,
};
use super::table_plan::{declared_columns, model_row_keys, SEPARATOR};

/// One parsed cell of the source table with its grid position descriptor.
pub(super) struct FrameSpan<'a> {
    pub(super) descriptor: TableSpanCell,
    cell_index: usize,
    cell: &'a TableCellText,
}

/// Builds descriptors from a frame, honouring both full rows (one `<a:tc>` per
/// grid slot, with continuation markers) and sparse rows where an origin cell
/// with `gridSpan` advances the column cursor.
pub(super) fn frame_spans(frame: &TableFrame, cols: usize) -> Option<Vec<FrameSpan<'_>>> {
    let rows = frame.rows.len();
    if rows == 0 || cols == 0 {
        return None;
    }
    let mut out = Vec::new();
    for (row_index, row) in frame.rows.iter().enumerate() {
        if row.is_empty() || row.len() > cols {
            return None;
        }
        let full_row = row.len() == cols;
        let mut cursor = 0usize;
        for (cell_index, cell) in row.iter().enumerate() {
            let col = if full_row { cell_index } else { cursor };
            let descriptor = TableSpanCell {
                row: row_index,
                col,
                grid_span: cell.grid_span,
                row_span: cell.row_span,
                h_merge: cell.h_merge,
                v_merge: cell.v_merge,
            };
            if !full_row {
                if cell.grid_span == 0 || cell.row_span == 0 {
                    // Let the shared planner report the zero span explicitly.
                    cursor = cursor.saturating_add(1);
                } else if cell.h_merge || cell.v_merge {
                    cursor = cursor.checked_add(1)?;
                } else {
                    cursor = cursor.checked_add(cell.grid_span)?;
                }
            }
            out.push(FrameSpan {
                descriptor,
                cell_index,
                cell,
            });
        }
        if !full_row && cursor > cols {
            return None;
        }
    }
    Some(out)
}

/// Effective row keys at grid resolution: owner text on the origin slot and an
/// empty key on every merged continuation slot.
fn merged_row_keys(
    rows: usize,
    cols: usize,
    spans: &[FrameSpan<'_>],
    owners: &[GridOwner],
) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(rows);
    for row in 0..rows {
        let mut cells = Vec::with_capacity(cols);
        for col in 0..cols {
            let owner = owners.get(row.checked_mul(cols)?.checked_add(col)?)?;
            if !owner.origin {
                cells.push(String::new());
                continue;
            }
            let origin = spans.iter().find(|span| {
                !span.descriptor.h_merge
                    && !span.descriptor.v_merge
                    && span.descriptor.row == owner.row
                    && span.descriptor.col == owner.col
            })?;
            cells.push(origin.cell.text.trim().to_string());
        }
        out.push(cells.join(SEPARATOR));
    }
    Some(out)
}

/// Rebuilds a merged table only for a single row insertion at a safe boundary.
pub(super) fn plan_merged_grid(
    frame: &TableFrame,
    table: &ModelTable,
    index: usize,
    table_index: usize,
    report: &mut PptxPatchReport,
) -> Option<TableGridPlan> {
    let refuse = |report: &mut PptxPatchReport| {
        report.warn(PptxPatchWarning::TableGridMerged {
            slide: index,
            table: table_index,
        });
    };
    let source_cols = declared_columns(frame);
    let source_rows = frame.rows.len();
    let model_cols = table.rows.iter().map(Vec::len).max().unwrap_or(0);
    if source_cols == 0
        || source_rows == 0
        || model_cols != source_cols
        || table.rows.len() != source_rows.checked_add(1)?
        || table.rows.iter().any(|row| row.len() != model_cols)
    {
        refuse(report);
        return None;
    }
    let spans = match frame_spans(frame, source_cols) {
        Some(spans) => spans,
        None => {
            refuse(report);
            return None;
        }
    };
    let descriptors: Vec<TableSpanCell> = spans.iter().map(|span| span.descriptor).collect();
    let owners = match build_table_occupancy(source_rows, source_cols, &descriptors) {
        Ok(owners) => owners,
        Err(_) => {
            refuse(report);
            return None;
        }
    };
    let Some(source_keys) = merged_row_keys(source_rows, source_cols, &spans, &owners) else {
        refuse(report);
        return None;
    };
    let (row_map, _removed) = align_entries(&source_keys, &model_row_keys(table));
    let mut inserted: Option<usize> = None;
    for (model_index, mapped) in row_map.iter().enumerate() {
        if mapped.is_none() {
            if inserted.is_some() {
                refuse(report);
                return None;
            }
            inserted = Some(model_index);
        }
    }
    let Some(before) = inserted else {
        refuse(report);
        return None;
    };
    if before > source_rows {
        refuse(report);
        return None;
    }
    for source_row in 0..source_rows {
        let expected_model = if source_row < before {
            source_row
        } else {
            source_row.saturating_add(1)
        };
        if row_map.get(expected_model).copied().flatten() != Some(source_row) {
            refuse(report);
            return None;
        }
    }

    let plan = match plan_merged_row_insert(source_rows, source_cols, &descriptors, before, &[]) {
        Ok(plan) => plan,
        Err(_) => {
            refuse(report);
            return None;
        }
    };
    for (model_index, model_row) in table.rows.iter().enumerate() {
        if model_index == before {
            continue;
        }
        let source_row = if model_index < before {
            model_index
        } else {
            model_index.saturating_sub(1)
        };
        for column in 0..source_cols {
            let owner = owners[source_row * source_cols + column];
            if !owner.origin && !model_row.get(column).map(|text| text.trim().is_empty()).unwrap_or(true) {
                refuse(report);
                return None;
            }
        }
    }
    let template_row = plan.template_row;
    let template_cells = frame.rows.get(template_row)?;
    if template_cells.len() != source_cols {
        refuse(report);
        return None;
    }
    let columns: Vec<TableColumnPlan> = (0..source_cols)
        .map(|column| TableColumnPlan {
            source: Some(column),
        })
        .collect();
    let mut rows = Vec::with_capacity(table.rows.len());
    for (model_index, model_row) in table.rows.iter().enumerate() {
        if model_index == before {
            let mut cells = Vec::with_capacity(source_cols);
            for column in 0..source_cols {
                let Some(template_column) = span_cell_index(&spans, template_row, column) else {
                    refuse(report);
                    return None;
                };
                let text = model_row.get(column).cloned().unwrap_or_default();
                if text.trim().is_empty() {
                    report.preserve_paragraph();
                } else {
                    report.reemit_paragraph();
                }
                cells.push(TableCellPlan {
                    template_row,
                    template_column,
                    text,
                    fresh: true,
                });
            }
            rows.push(TableRowPlan { template_row, cells });
            continue;
        }
        let source_row = if model_index < before {
            model_index
        } else {
            model_index.saturating_sub(1)
        };
        if source_row >= source_rows {
            refuse(report);
            return None;
        }
        let mut cells = Vec::new();
        for span in spans
            .iter()
            .filter(|span| span.descriptor.row == source_row)
        {
            let column = span.descriptor.col;
            let text = model_row.get(column).cloned().unwrap_or_default();
            if (span.descriptor.h_merge || span.descriptor.v_merge) && !text.trim().is_empty() {
                refuse(report);
                return None;
            }
            if span.cell.text.trim() == text.trim() {
                report.preserve_paragraph();
            } else {
                if !span.cell.has_run {
                    report.warn(PptxPatchWarning::TableCellUnanchored {
                        slide: index,
                        table: table_index,
                        row: model_index,
                        column,
                    });
                    return None;
                }
                report.reemit_paragraph();
            }
            cells.push(TableCellPlan {
                template_row: source_row,
                template_column: span.cell_index,
                text,
                fresh: false,
            });
        }
        rows.push(TableRowPlan {
            template_row: source_row,
            cells,
        });
    }
    Some(TableGridPlan { columns, rows })
}

/// Index of the source cell occupying an origin slot at `(row, column)`.
fn span_cell_index(spans: &[FrameSpan<'_>], row: usize, column: usize) -> Option<usize> {
    spans
        .iter()
        .find(|span| {
            span.descriptor.row == row
                && span.descriptor.col == column
                && !span.descriptor.h_merge
                && !span.descriptor.v_merge
        })
        .map(|span| span.cell_index)
}
