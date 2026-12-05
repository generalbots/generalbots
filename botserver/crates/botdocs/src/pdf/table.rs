//! Tables: model, column sizing, cell wrapping and paginated placement.
//!
//! A table is laid out as one *visual* line per cell line, each cell drawn at
//! its column's x position. The header row is repeated at the top of every page
//! the table continues on, and a row is never split across two pages unless it
//! is taller than the whole printable area.

use super::flow::Layouter;
use super::model::{Line, Segment, Tag, MARGIN, PAGE_WIDTH};
use super::text::measure;

pub(crate) const TABLE_SIZE: f32 = 9.5;
pub(crate) const TABLE_LEADING: f32 = 12.0;
/// Horizontal padding inside a cell (half on each side).
const CELL_GAP: f32 = 8.0;
const MIN_COLUMN: f32 = 36.0;
const ROW_PADDING: f32 = 4.0;

/// A table recovered from the editor HTML.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<TableRow>,
}

/// One table row; `header` marks the `<th>` row that repeats across pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableRow {
    pub header: bool,
    pub cells: Vec<String>,
}

impl Table {
    pub fn column_count(&self) -> usize {
        self.rows
            .iter()
            .map(|row| row.cells.len())
            .max()
            .unwrap_or(0)
    }

    pub fn header_row(&self) -> Option<&TableRow> {
        self.rows.iter().find(|row| row.header)
    }
}

/// Column widths in points, proportional to the widest cell of each column.
pub(crate) fn column_widths(table: &Table, total: f32) -> Vec<f32> {
    let columns = table.column_count().max(1);
    let mut weights = vec![1.0_f32; columns];
    for row in &table.rows {
        for (index, cell) in row.cells.iter().enumerate() {
            if index >= columns {
                break;
            }
            let width = cell.chars().count().clamp(4, 32) as f32;
            weights[index] = weights[index].max(width);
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

/// Greedy word wrap of one cell into the lines that fit its column.
pub(crate) fn wrap_cell(text: &str, width: f32) -> Vec<String> {
    let available = (width - CELL_GAP).max(TABLE_LEADING);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut line_width = 0.0;
    for word in text.split_whitespace() {
        let word_width = measure(word, TABLE_SIZE, false, false);
        let space = if line.is_empty() {
            0.0
        } else {
            measure(" ", TABLE_SIZE, false, false)
        };
        if !line.is_empty() && line_width + space + word_width > available {
            lines.push(std::mem::take(&mut line));
            line_width = 0.0;
        }
        if !line.is_empty() {
            line.push(' ');
            line_width += measure(" ", TABLE_SIZE, false, false);
        }
        line.push_str(word);
        line_width += word_width;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Height a row occupies on the page, in points.
fn row_height(row: &TableRow, widths: &[f32]) -> f32 {
    let lines = row
        .cells
        .iter()
        .enumerate()
        .map(|(index, cell)| {
            let width = widths.get(index).copied().unwrap_or(MIN_COLUMN);
            wrap_cell(cell, width).len()
        })
        .max()
        .unwrap_or(1);
    lines as f32 * TABLE_LEADING + ROW_PADDING
}

impl Layouter {
    /// Lays a table out at the current cursor, repeating its header row on
    /// every page it continues on.
    pub(crate) fn add_table(&mut self, table: &Table, block: usize) {
        let columns = table.column_count();
        if columns == 0 {
            return;
        }
        let widths = column_widths(table, PAGE_WIDTH - MARGIN * 2.0);
        let header = table.header_row().cloned();

        for row in &table.rows {
            let height = row_height(row, &widths);
            // Keep the row whole; a row that fits nowhere is clipped below.
            let needs_page = self.cursor() - height < self.content_bottom();
            if needs_page && !self.page_is_empty() {
                self.start_page();
                if let Some(header) = &header {
                    if !row.header {
                        self.draw_row(header, &widths, block, true);
                    }
                }
            }
            self.draw_row(row, &widths, block, row.header);
        }
    }

    fn draw_row(&mut self, row: &TableRow, widths: &[f32], block: usize, header: bool) {
        let start_y = self.cursor();
        let bottom = self.content_bottom();
        let mut tallest = 1;
        for (column, width) in widths.iter().enumerate() {
            let text = row.cells.get(column).map(String::as_str).unwrap_or("");
            let lines = wrap_cell(text, *width);
            tallest = tallest.max(lines.len());
            let x = MARGIN + widths[..column].iter().sum::<f32>();
            for (index, content) in lines.iter().enumerate() {
                let y = start_y - index as f32 * TABLE_LEADING;
                if y < bottom {
                    break;
                }
                self.push_at(Line {
                    x,
                    y,
                    size: TABLE_SIZE,
                    segments: vec![Segment {
                        text: content.clone(),
                        bold: header,
                        italic: false,
                        mono: false,
                    }],
                    width: measure(content, TABLE_SIZE, header, false),
                    link: None,
                    tag: Some(if header { Tag::Th } else { Tag::Td }),
                    block,
                });
            }
        }
        self.set_cursor(start_y - tallest as f32 * TABLE_LEADING - ROW_PADDING);
    }
}
