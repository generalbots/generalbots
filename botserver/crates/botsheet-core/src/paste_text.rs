//! Bounded tabular-text decoder shared by native Sheet/Project paste and WASM
//! (#4836).
//!
//! Mirrors the Project task-sheet parser: tab-separated when a tab is present,
//! otherwise comma-separated; double-quoted fields with `""` escapes; CRLF,
//! LF and CR row endings; empty middle fields and a trailing tab are kept. One
//! trailing all-empty row is ignored. Every input and output dimension is
//! bounded before allocation.

use crate::paste_plan::{
    PasteRefusal, MAX_PASTE_CELLS, MAX_PASTE_DIMENSION, MAX_TABULAR_TEXT_BYTES,
};

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DecodedGrid {
    /// Rows keep their original widths (ragged input stays ragged).
    pub rows: Vec<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodedCell {
    pub row_offset: u32,
    pub col_offset: u32,
    pub value: String,
}

impl DecodedGrid {
    pub fn row_count(&self) -> u32 {
        u32::try_from(self.rows.len()).unwrap_or(u32::MAX)
    }

    pub fn col_count(&self) -> u32 {
        let width = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        u32::try_from(width).unwrap_or(u32::MAX)
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn row_widths(&self) -> Vec<usize> {
        self.rows.iter().map(Vec::len).collect()
    }

    pub fn flat_cells(&self) -> Vec<DecodedCell> {
        let mut cells = Vec::new();
        for (row_index, row) in self.rows.iter().enumerate() {
            for (col_index, value) in row.iter().enumerate() {
                cells.push(DecodedCell {
                    row_offset: u32::try_from(row_index).unwrap_or(u32::MAX),
                    col_offset: u32::try_from(col_index).unwrap_or(u32::MAX),
                    value: value.clone(),
                });
            }
        }
        cells
    }
}

fn budget_error(cells: usize) -> PasteRefusal {
    PasteRefusal::OverBudget {
        cells: cells as u64,
        maximum: MAX_PASTE_CELLS,
    }
}

fn push_field(
    row: &mut Vec<String>,
    cell: &mut String,
    total_cells: &mut usize,
) -> Result<(), PasteRefusal> {
    row.push(std::mem::take(cell));
    *total_cells = total_cells.saturating_add(1);
    if row.len() > MAX_PASTE_DIMENSION as usize || *total_cells > MAX_PASTE_CELLS {
        return Err(budget_error(*total_cells));
    }
    Ok(())
}

fn push_row(
    rows: &mut Vec<Vec<String>>,
    row: &mut Vec<String>,
) -> Result<(), PasteRefusal> {
    rows.push(std::mem::take(row));
    if rows.len() > MAX_PASTE_DIMENSION as usize || rows.len() > MAX_PASTE_CELLS {
        return Err(budget_error(rows.len()));
    }
    Ok(())
}

/// Decodes clipboard tabular text into rows with empty fields preserved.
pub fn decode_tabular_text(text: &str) -> Result<DecodedGrid, PasteRefusal> {
    if text.len() > MAX_TABULAR_TEXT_BYTES {
        return Err(PasteRefusal::TooLarge(format!(
            "Clipboard text exceeds the {MAX_TABULAR_TEXT_BYTES}-byte limit"
        )));
    }
    let delimiter = if text.contains('\t') { '\t' } else { ',' };
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut in_quotes = false;
    let mut total_cells = 0usize;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cell.push(ch);
            }
        } else if ch == '"' && cell.is_empty() {
            in_quotes = true;
        } else if ch == delimiter {
            push_field(&mut row, &mut cell, &mut total_cells)?;
        } else if ch == '\n' {
            push_field(&mut row, &mut cell, &mut total_cells)?;
            push_row(&mut rows, &mut row)?;
        } else if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            push_field(&mut row, &mut cell, &mut total_cells)?;
            push_row(&mut rows, &mut row)?;
        } else {
            cell.push(ch);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        push_field(&mut row, &mut cell, &mut total_cells)?;
        push_row(&mut rows, &mut row)?;
    }
    if rows
        .last()
        .is_some_and(|last| last.iter().all(String::is_empty))
    {
        rows.pop();
    }
    Ok(DecodedGrid { rows })
}
