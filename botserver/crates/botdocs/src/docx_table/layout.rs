//! Resolve Word table styles, conditional formatting and merges into a layout.

use std::collections::HashMap;

use super::html::{cell_open_tag, row_open_tag, table_open_tag, CellTagSpec, TableOpenSpec};
use super::layout_conditions::{apply_conditionals, apply_direct_cell, ConditionalContext};
pub(crate) use super::layout_conditions::CellFormat;
use super::model::{Border, BorderSet, DocxTable, Shading, VerticalMerge, WidthKind};
use super::style::{CellStyleProps, StyleConditional, StyleSheet, TableStyleProps, TextStyle};

pub(crate) struct TableLayout {
    pub(crate) table_open: String,
    pub(crate) header_rows: usize,
    pub(crate) rows: Vec<RowLayout>,
    pub(crate) compatibility_note: Option<String>,
}

pub(crate) struct RowLayout {
    pub(crate) open: String,
    pub(crate) cells: Vec<CellLayout>,
    pub(crate) grid_before: usize,
    pub(crate) grid_after: usize,
    pub(crate) grid_after_start: usize,
}

#[derive(Default)]
pub(crate) struct CellLayout {
    pub(crate) open: String,
    pub(crate) continuation: bool,
}


pub(crate) fn build_layout(table: &DocxTable, styles: &StyleSheet) -> TableLayout {
    let style_id = table
        .style_id
        .clone()
        .or_else(|| styles.default_table_style.clone());
    let resolved_style = style_id
        .as_deref()
        .and_then(|id| styles.resolve(id))
        .or_else(|| {
            table.style_id.as_ref().and_then(|_| {
                styles
                    .default_table_style
                    .as_deref()
                    .and_then(|id| styles.resolve(id))
            })
        });
    let style_table: TableStyleProps = resolved_style
        .as_ref()
        .map(|style| style.table.clone())
        .unwrap_or_default();
    let style_cell: CellStyleProps = resolved_style
        .as_ref()
        .map(|style| style.cell.clone())
        .unwrap_or_default();
    let style_text: TextStyle = resolved_style
        .as_ref()
        .map(|style| style.text.clone())
        .unwrap_or_default();
    let conditionals: HashMap<String, StyleConditional> = resolved_style
        .as_ref()
        .map(|style| style.conditionals.clone())
        .unwrap_or_default();

    let width = table.width.or(style_table.width);
    let justification = table
        .justification
        .clone()
        .or_else(|| style_table.justification.clone());
    let indent = table.indent.clone().or_else(|| style_table.indent.clone());
    let cell_spacing = table
        .cell_spacing
        .clone()
        .or_else(|| style_table.cell_spacing.clone());
    let layout = table.layout.clone().or_else(|| style_table.layout.clone());
    let table_borders = style_table.borders.overlay(&table.borders);
    let table_margins = style_table.cell_margins.overlay(&table.cell_margins);
    let table_shading = table
        .shading
        .clone()
        .or_else(|| style_table.shading.clone());
    let row_band_size = table
        .row_band_size
        .or(style_table.row_band_size)
        .unwrap_or(1)
        .max(1);
    let col_band_size = table
        .col_band_size
        .or(style_table.col_band_size)
        .unwrap_or(1)
        .max(1);
    let row_count = table.rows.len();
    let col_count = table.column_count().max(1);
    let grid = effective_grid(table, col_count);
    let (rowspans, skips, cell_columns) = resolve_merges(table);

    let mut header_rows = 0usize;
    for row in &table.rows {
        if row.header {
            header_rows += 1;
        } else {
            break;
        }
    }
    let repeat_header = table.rows.iter().any(|row| row.header);
    let mut any_visible_border = table_borders.has_visible();
    let conditional_context = ConditionalContext {
        conditionals: &conditionals,
        look: &table.look,
        row_count,
        col_count,
        row_band_size,
        col_band_size,
    };

    let mut unsupported = table.unsupported.clone();
    if let Some(shading) = &table_shading {
        if has_unsupported_shading_pattern(shading) {
            unsupported.push("shading pattern".to_string());
        }
    }
    let mut rows = Vec::with_capacity(row_count);
    for (row_index, row) in table.rows.iter().enumerate() {
        let mut cells = Vec::with_capacity(row.cells.len());
        for (cell_index, cell) in row.cells.iter().enumerate() {
            if skips[row_index][cell_index] {
                cells.push(CellLayout {
                    open: String::new(),
                    continuation: true,
                });
                continue;
            }
            let start_col = cell_columns[row_index][cell_index];
            let span = cell.grid_span.max(1);
            let rowspan = rowspans[row_index][cell_index].max(1);
            let mut format = CellFormat {
                borders: style_cell.borders.clone(),
                shading: style_cell.shading.clone(),
                margins: style_cell.margins.clone(),
                vertical_align: style_cell.vertical_align.clone(),
                text_direction: style_cell.text_direction.clone(),
                no_wrap: style_cell.no_wrap.unwrap_or(false),
                text: style_text.clone(),
                text_align: style_text.alignment.clone(),
                rtl: false,
            };
            apply_conditionals(
                &mut format,
                &conditional_context,
                row_index,
                start_col,
                rowspan,
                span,
            );
            apply_direct_cell(&mut format, cell);
            if let Some(shading) = &format.shading {
                if has_unsupported_shading_pattern(shading) {
                    unsupported.push("shading pattern".to_string());
                }
            }

            let top = table_border_side(
                &table_borders,
                "top",
                row_index == 0,
            );
            let right = table_border_side(
                &table_borders,
                "right",
                start_col + span >= col_count,
            );
            let bottom = table_border_side(
                &table_borders,
                "bottom",
                row_index + rowspan >= row_count,
            );
            let left = table_border_side(
                &table_borders,
                "left",
                start_col == 0,
            );
            let sides = [
                edge_border(format.borders.top.as_ref(), top),
                edge_border(format.borders.right.as_ref(), right),
                edge_border(format.borders.bottom.as_ref(), bottom),
                edge_border(format.borders.left.as_ref(), left),
            ];
            if sides.iter().flatten().any(Border::is_visible) {
                any_visible_border = true;
            }
            let open = cell_open_tag(CellTagSpec {
                cell,
                is_header_row: row.header,
                start_col,
                span,
                rowspan,
                format: &format,
                sides,
                table_margins: &table_margins,
                grid: &grid,
                layout: layout.as_deref(),
            });
            cells.push(CellLayout {
                open,
                continuation: false,
            });
        }
        let grid_after_start = col_count.saturating_sub(row.grid_after);
        rows.push(RowLayout {
            open: row_open_tag(row),
            cells,
            grid_before: row.grid_before,
            grid_after: row.grid_after,
            grid_after_start,
        });
    }

    for row in &table.rows {
        unsupported.extend(row.unsupported.iter().cloned());
        for cell in &row.cells {
            unsupported.extend(cell.unsupported.iter().cloned());
            if let Some(shading) = &cell.shading {
                if has_unsupported_shading_pattern(shading) {
                    unsupported.push("shading pattern".to_string());
                }
            }
        }
    }
    unsupported.sort();
    unsupported.dedup();

    let compatibility_note = (!unsupported.is_empty()).then(|| {
        format!(
            "Compatibility note: some Word table formatting is not fully supported in this editor: {}.",
            unsupported.join(", ")
        )
    });
    let table_open = table_open_tag(TableOpenSpec {
        table,
        width,
        justification: justification.as_deref(),
        indent: indent.as_ref(),
        cell_spacing: cell_spacing.as_ref(),
        layout: layout.as_deref(),
        grid: &grid,
        col_count,
        header_rows,
        repeat_header,
        style_id: style_id.as_deref(),
        any_visible_border,
        shading: table_shading.as_ref(),
        unsupported: &unsupported,
    });

    TableLayout {
        table_open,
        header_rows,
        rows,
        compatibility_note,
    }
}

fn has_unsupported_shading_pattern(shading: &Shading) -> bool {
    shading
        .pattern
        .as_deref()
        .map(|pattern| {
            let pattern = pattern.trim().to_ascii_lowercase();
            !pattern.is_empty()
                && !matches!(
                    pattern.as_str(),
                    "clear" | "solid" | "nil" | "none"
                )
        })
        .unwrap_or(false)
}

fn table_border_side(borders: &BorderSet, side: &str, outer: bool) -> Option<Border> {
    match side {
        "top" => {
            if outer {
                borders.top.clone()
            } else {
                borders.inside_h.clone()
            }
        }
        "bottom" => {
            if outer {
                borders.bottom.clone()
            } else {
                borders.inside_h.clone()
            }
        }
        "left" => {
            if outer {
                borders.left.clone()
            } else {
                borders.inside_v.clone()
            }
        }
        "right" => {
            if outer {
                borders.right.clone()
            } else {
                borders.inside_v.clone()
            }
        }
        _ => None,
    }
}

fn edge_border(cell: Option<&Border>, table: Option<Border>) -> Option<Border> {
    match cell {
        Some(border) => Some(border.clone()),
        None => table,
    }
}

fn resolve_merges(table: &DocxTable) -> (Vec<Vec<usize>>, Vec<Vec<bool>>, Vec<Vec<usize>>) {
    let row_count = table.rows.len();
    let mut rowspans: Vec<Vec<usize>> = table
        .rows
        .iter()
        .map(|row| vec![1usize; row.cells.len()])
        .collect();
    let mut skips: Vec<Vec<bool>> = table
        .rows
        .iter()
        .map(|row| vec![false; row.cells.len()])
        .collect();
    let mut columns: Vec<Vec<usize>> = table
        .rows
        .iter()
        .map(|row| vec![0usize; row.cells.len()])
        .collect();
    let mut active: Vec<(usize, usize, usize, usize)> = Vec::new();
    for row_index in 0..row_count {
        let row = &table.rows[row_index];
        let mut next_active: Vec<(usize, usize, usize, usize)> = Vec::new();
        let mut col = row.grid_before;
        for (cell_index, cell) in row.cells.iter().enumerate() {
            let mut span = cell.grid_span.max(1);
            if cell.v_merge == Some(VerticalMerge::Continue) {
                if let Some(origin) = active.iter().find(|entry| entry.0 == col).copied() {
                    span = origin.1.max(1);
                    skips[row_index][cell_index] = true;
                    if let Some(value) = rowspans
                        .get_mut(origin.2)
                        .and_then(|row| row.get_mut(origin.3))
                    {
                        *value += 1;
                    }
                    if !next_active
                        .iter()
                        .any(|entry| entry.2 == origin.2 && entry.3 == origin.3)
                    {
                        next_active.push(origin);
                    }
                }
            } else if cell.v_merge == Some(VerticalMerge::Restart) {
                next_active.push((col, span, row_index, cell_index));
            }
            columns[row_index][cell_index] = col;
            col += span;
        }
        active = next_active;
    }
    (rowspans, skips, columns)
}

fn effective_grid(table: &DocxTable, col_count: usize) -> Vec<u32> {
    let mut grid = vec![0u32; col_count];
    for (index, width) in table.grid.iter().enumerate() {
        if index < grid.len() {
            grid[index] = *width;
        }
    }
    for row in &table.rows {
        let mut col = row.grid_before;
        for cell in &row.cells {
            let span = cell.grid_span.max(1);
            if let Some(width) = cell.width {
                if width.kind == WidthKind::Dxa && width.value > 0 {
                    let start = col.min(grid.len());
                    let end = (col + span).min(grid.len());
                    let count = end.saturating_sub(start);
                    if count > 0 {
                        let base = width.value / count as u32;
                        let remainder = width.value % count as u32;
                        for offset in 0..count {
                            let slot = &mut grid[start + offset];
                            if *slot == 0 {
                                let extra = if (offset as u32) < remainder { 1 } else { 0 };
                                *slot = base + extra;
                            }
                        }
                    }
                }
            }
            col += span;
        }
    }
    grid
}

