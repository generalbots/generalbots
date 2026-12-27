//! Structural surgery on one slide part: a shape the model added or removed,
//! and a table whose grid changed (#3268).
//!
//! Both edits were typed refusals before: the editor model carries paragraphs
//! and a rectangle, not shape XML, and it carries a cell grid, not `a:tblGrid`.
//! The package already holds every element the answer needs, so a structural
//! edit clones the nearest source slot and writes the model's text and geometry
//! into the copy:
//!
//! * a new shape clones the neighbouring `p:sp` (its `p:nvSpPr`, `p:spPr`,
//!   `p:txBody`, fill, borders, effects) and gets a fresh `p:cNvPr/@id`;
//! * a removed shape drops its `p:sp` block;
//! * a table row/column is rebuilt by cloning one `<a:tr>` and one `<a:tc>` per
//!   slot and re-emitting `<a:tblGrid>` with the model's column count.
//!
//! Cells and shapes the model did not change are copied byte for byte, and the
//! frame's `a:ext` follows the new grid so the table does not overflow.

use super::edits::{apply_edits, single_line, Edit};
use super::plan::{
    SlideStructure, TableCellPlan, TableColumnPlan, TableGridPatch, TableGridPlan, TableRowPlan,
};
use super::scan::{escape_xml, find_open, paragraphs};
use super::table::TableFrame;
use super::timing::scan_timing;

/// Every structural splice of one slide part.
pub(crate) fn slide_structure_edits(
    xml: &str,
    structure: &SlideStructure,
) -> Result<Vec<Edit>, String> {
    let mut edits = Vec::new();
    let mut seq = 0usize;
    let shapes = super::scan::scan_shapes(xml);
    let tables = super::table::scan_tables(xml);
    let timing = scan_timing(xml);

    super::shape_structure::apply_shape_structure(
        xml,
        &shapes,
        &timing,
        &structure.shapes,
        &structure.part,
        &mut edits,
        &mut seq,
    )?;

    for patch in &structure.tables {
        let frame = tables.get(patch.table).ok_or_else(|| {
            format!(
                "{}: table {} is not in the source package",
                structure.part, patch.table
            )
        })?;
        table_grid_edits(xml, frame, patch, &mut edits, &mut seq)?;
    }
    Ok(edits)
}

/// Rebuilds `<a:tblGrid>` and the row list of one frame from cloned slots.
fn table_grid_edits(
    xml: &str,
    frame: &TableFrame,
    patch: &TableGridPatch,
    edits: &mut Vec<Edit>,
    seq: &mut usize,
) -> Result<(), String> {
    let Some((grid_start, grid_end)) = frame.grid_range else {
        return Err("the table has no a:tblGrid to rebuild".to_string());
    };
    let grid_slice = xml
        .get(grid_start..grid_end)
        .ok_or_else(|| "the table grid is outside the slide XML".to_string())?;
    let grid_open_end = grid_slice
        .find('>')
        .map(|at| grid_start + at + 1)
        .ok_or_else(|| "the table grid has an unterminated a:tblGrid".to_string())?;
    let grid_open = xml.get(grid_start..grid_open_end).unwrap_or("");

    let mut columns = String::new();
    let mut resolved: Option<usize> = None;
    for column in &patch.grid.columns {
        let index = column_source(column, resolved, frame)
            .ok_or_else(|| "the table has no a:gridCol to clone".to_string())?;
        let source = frame
            .grid
            .get(index)
            .ok_or_else(|| format!("the table has no grid column {index} to clone"))?;
        columns.push_str(xml.get(source.start..source.end).unwrap_or(""));
        resolved = Some(index);
    }

    let mut rows = String::new();
    for row in &patch.grid.rows {
        rows.push_str(&render_row(xml, frame, row)?);
    }

    let end = frame
        .rows_range
        .map(|(_, to)| to)
        .unwrap_or(grid_end)
        .max(grid_end);
    let replacement = format!("{grid_open}{columns}</a:tblGrid>{rows}");
    edits.push(Edit::new(grid_start, end, replacement, *seq));
    *seq = seq.saturating_add(1);

    if let Some(((cx_start, cx_end), (cy_start, cy_end))) = frame.frame_ext {
        let widths: Option<Vec<i64>> = frame.grid.iter().map(|column| column.width).collect();
        if let Some(widths) = widths {
            let mut total = 0i64;
            let mut resolved: Option<usize> = None;
            for column in &patch.grid.columns {
                let index = column_source(column, resolved, frame).unwrap_or(0);
                total = total.saturating_add(widths.get(index).copied().unwrap_or(0));
                resolved = Some(index);
            }
            let current = xml
                .get(cx_start..cx_end)
                .and_then(|value| value.trim().parse::<i64>().ok());
            if current != Some(total) {
                edits.push(Edit::new(cx_start, cx_end, total.to_string(), *seq));
                *seq = seq.saturating_add(1);
            }
        }
        if let Some(total) = row_total(&patch.grid, &frame.row_heights) {
            let current = xml
                .get(cy_start..cy_end)
                .and_then(|value| value.trim().parse::<i64>().ok());
            if current != Some(total) {
                edits.push(Edit::new(cy_start, cy_end, total.to_string(), *seq));
                *seq = seq.saturating_add(1);
            }
        }
    }
    Ok(())
}

/// The source column a planned column clones: its own, else the previous
/// resolved one (a new column copies its neighbour), else the first.
fn column_source(
    column: &TableColumnPlan,
    resolved: Option<usize>,
    frame: &TableFrame,
) -> Option<usize> {
    column
        .source
        .or(resolved)
        .or_else(|| (!frame.grid.is_empty()).then_some(0))
}

/// The height the rebuilt rows sum to, when every source row carries `@h`.
fn row_total(grid: &TableGridPlan, heights: &[Option<i64>]) -> Option<i64> {
    let mut total = 0i64;
    for row in &grid.rows {
        total = total.saturating_add(heights.get(row.template_row).copied().flatten()?);
    }
    Some(total)
}

/// One `<a:tr>` from its template row, with the planned cells.
fn render_row(xml: &str, frame: &TableFrame, row: &TableRowPlan) -> Result<String, String> {
    let (start, end) = frame
        .row_ranges
        .get(row.template_row)
        .copied()
        .ok_or_else(|| format!("the table has no row {} to clone", row.template_row))?;
    let slice = xml
        .get(start..end)
        .ok_or_else(|| "a table row is outside the slide XML".to_string())?;
    let close_at = slice
        .rfind("</a:tr>")
        .ok_or_else(|| "a table row does not close with </a:tr>".to_string())?;
    // `<a:tr …>` and an optional `<a:trPr>` are kept verbatim; the cells are
    // the model's grid.
    let prefix = match find_open(slice, 0, "<a:tc") {
        Some(at) => slice.get(..at).unwrap_or(slice),
        None => slice.get(..close_at).unwrap_or(slice),
    };
    let mut cells = String::new();
    for cell in &row.cells {
        cells.push_str(&render_cell(xml, frame, cell)?);
    }
    Ok(format!("{prefix}{cells}</a:tr>"))
}

/// One `<a:tc>` from its template cell, carrying the model text.
fn render_cell(xml: &str, frame: &TableFrame, cell: &TableCellPlan) -> Result<String, String> {
    let source = frame
        .rows
        .get(cell.template_row)
        .and_then(|row| row.get(cell.template_column))
        .ok_or_else(|| {
            format!(
                "the table has no cell {}:{} to clone",
                cell.template_row, cell.template_column
            )
        })?;
    let slice = xml
        .get(source.start..source.end)
        .ok_or_else(|| "a table cell is outside the slide XML".to_string())?;
    if cell.fresh {
        return super::table_fresh::render_fresh_cell(slice, &single_line(&cell.text));
    }
    if source.text.trim() == cell.text.trim() {
        return Ok(slice.to_string());
    }
    let text = single_line(&cell.text);
    let visible: Vec<_> = paragraphs(slice)
        .into_iter()
        .filter(|paragraph| !paragraph.text.trim().is_empty())
        .collect();
    let first = visible
        .first()
        .ok_or_else(|| "a cloned cell has no paragraph to write into".to_string())?;
    if first.runs.is_empty() {
        return Err("a cloned cell has no text run to write into".to_string());
    }
    let mut edits = Vec::new();
    for (index, (from, to)) in first.runs.iter().enumerate() {
        edits.push(Edit::new(
            *from,
            *to,
            if index == 0 {
                escape_xml(&text)
            } else {
                String::new()
            },
            index,
        ));
    }
    apply_edits(slice, edits)
}
