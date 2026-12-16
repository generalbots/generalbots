//! Tables: model, column sizing, cell wrapping and paginated placement.
//!
//! A table is laid out as one *visual* line per cell line, each cell drawn at
//! its column's x position. The header row is repeated at the top of every page
//! the table continues on. A row that fits whole is moved to a new page when it
//! does not fit the remaining space; a row taller than a whole page is split
//! line by line across pages so no text is dropped (#4209).
//!
//! Cells carry `colspan`/`rowspan` grid geometry, so a merged cell takes the
//! combined width of its columns and later cells keep their own columns instead
//! of shifting left.

use super::flow::Layouter;
use super::model::{Line, Segment, Tag, MARGIN, PAGE_WIDTH};
use super::text::measure;

pub(crate) const TABLE_SIZE: f32 = 9.5;
pub(crate) const TABLE_LEADING: f32 = 12.0;
/// Horizontal padding inside a cell (half on each side).
const CELL_GAP: f32 = 8.0;
const MIN_COLUMN: f32 = 36.0;
const ROW_PADDING: f32 = 4.0;
/// Upper bound for colspan/rowspan, keeping pathological HTML bounded.
const MAX_SPAN: usize = 64;

/// A table recovered from the editor HTML.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Table {
    pub rows: Vec<TableRow>,
}

/// One table row; `header` marks the `<th>` row that repeats across pages.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TableRow {
    pub header: bool,
    pub cells: Vec<TableCell>,
}

/// One table cell with its HTML merge geometry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableCell {
    pub text: String,
    pub colspan: usize,
    pub rowspan: usize,
}

impl Default for TableCell {
    fn default() -> Self {
        Self {
            text: String::new(),
            colspan: 1,
            rowspan: 1,
        }
    }
}

impl TableCell {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            colspan: 1,
            rowspan: 1,
        }
    }

    pub fn spanning(text: impl Into<String>, colspan: usize, rowspan: usize) -> Self {
        Self {
            text: text.into(),
            colspan: colspan.clamp(1, MAX_SPAN),
            rowspan: rowspan.clamp(1, MAX_SPAN),
        }
    }
}

impl Table {
    pub fn column_count(&self) -> usize {
        grid(self).columns
    }

    pub fn header_row(&self) -> Option<&TableRow> {
        self.rows.iter().find(|row| row.header)
    }
}

/// One cell resolved to a column position in the table grid.
struct PlacedCell<'a> {
    cell: &'a TableCell,
    column: usize,
    colspan: usize,
}

/// Resolved grid: one entry per row with each cell's starting column/span.
struct Grid<'a> {
    columns: usize,
    rows: Vec<Vec<PlacedCell<'a>>>,
}

/// Places cells on the grid, skipping columns occupied by a `rowspan` from a
/// previous row so every cell keeps its authored column geometry.
fn grid(table: &Table) -> Grid<'_> {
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

/// Greedy word wrap of one cell into the lines that fit its column.
///
/// A single word wider than the column is broken between characters instead of
/// overflowing the cell, so long unbroken content stays inside its merged cell
/// and is never clipped.
pub(crate) fn wrap_cell(text: &str, width: f32) -> Vec<String> {
    wrap_cell_styled(text, width, false)
}

fn wrap_cell_styled(text: &str, width: f32, bold: bool) -> Vec<String> {
    let available = (width - CELL_GAP).max(1.0);
    let space_width = measure(" ", TABLE_SIZE, bold, false);
    let mut lines: Vec<String> = Vec::new();
    let mut line = String::new();
    let mut line_width = 0.0;
    for word in text.split_whitespace() {
        let word_width = measure(word, TABLE_SIZE, bold, false);
        if !line.is_empty() && line_width + space_width + word_width <= available {
            line.push(' ');
            line.push_str(word);
            line_width += space_width + word_width;
            continue;
        }
        if !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            line_width = 0.0;
        }
        if word_width <= available {
            line.push_str(word);
            line_width = word_width;
            continue;
        }
        for ch in word.chars() {
            let mut buffer = [0_u8; 4];
            let encoded = ch.encode_utf8(&mut buffer);
            let char_width = measure(encoded, TABLE_SIZE, bold, false);
            if !line.is_empty() && line_width + char_width > available {
                lines.push(std::mem::take(&mut line));
                line_width = 0.0;
            }
            line.push(ch);
            line_width += char_width;
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// A cell wrapped to its final column width, ready to draw on any page.
struct LaidCell {
    x: f32,
    lines: Vec<String>,
}

/// A row wrapped once, so continuation pages reuse the exact same geometry.
struct LaidRow {
    header: bool,
    cells: Vec<LaidCell>,
    line_count: usize,
}

impl LaidRow {
    fn height(&self) -> f32 {
        self.line_count as f32 * TABLE_LEADING + ROW_PADDING
    }
}

fn lay_row(row: &TableRow, placed: &[PlacedCell<'_>], widths: &[f32]) -> LaidRow {
    let mut cells = Vec::with_capacity(placed.len());
    let mut line_count = 0usize;
    for item in placed {
        let x = MARGIN + widths.iter().take(item.column).sum::<f32>();
        let width = widths
            .iter()
            .skip(item.column)
            .take(item.colspan)
            .sum::<f32>();
        let lines = if row.header {
            wrap_cell_styled(&item.cell.text, width, true)
        } else {
            wrap_cell(&item.cell.text, width)
        };
        line_count = line_count.max(lines.len());
        cells.push(LaidCell { x, lines });
    }
    LaidRow {
        header: row.header,
        cells,
        line_count: line_count.max(1),
    }
}

impl Layouter {
    /// Lays a table out at the current cursor, repeating its header rows on
    /// every page it continues on and splitting oversized rows line by line.
    pub(crate) fn add_table(&mut self, table: &Table, block: usize) {
        let layout = grid(table);
        if layout.columns == 0 {
            return;
        }
        let widths = column_widths(table, PAGE_WIDTH - MARGIN * 2.0);
        let laid: Vec<LaidRow> = table
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| lay_row(row, &layout.rows[index], &widths))
            .collect();
        let header_indices: Vec<usize> = laid
            .iter()
            .enumerate()
            .filter_map(|(index, row)| row.header.then_some(index))
            .collect();
        let body_height = self.content_top() - self.content_bottom();

        for (index, row) in laid.iter().enumerate() {
            let headers: Vec<&LaidRow> = header_indices
                .iter()
                .filter(|&&header_index| header_index < index)
                .map(|&header_index| &laid[header_index])
                .collect();
            let headers_height: f32 = headers.iter().map(|header| header.height()).sum();
            let fresh_height = (body_height - headers_height).max(0.0);
            let height = row.height();
            let needs_page = self.cursor() - height < self.content_bottom();
            // A row taller than a whole continuation page cannot benefit from
            // moving it first: split it from the current page so no page is
            // left with only the repeated header.
            let oversized_for_page = height > fresh_height;
            if needs_page && !self.page_is_empty() && !oversized_for_page {
                self.start_page();
                self.place_headers(&headers, block);
            }
            self.place_row(row, block, &headers);
        }
    }

    fn place_headers(&mut self, headers: &[&LaidRow], block: usize) {
        for header in headers {
            self.place_row(header, block, &[]);
        }
    }

    fn headers_leave_room(&self, headers: &[&LaidRow]) -> bool {
        if headers.is_empty() {
            return true;
        }
        let headers_height: f32 = headers.iter().map(|header| header.height()).sum();
        let body_height = self.content_top() - self.content_bottom();
        headers_height + TABLE_LEADING + ROW_PADDING <= body_height
    }

    fn repeat_headers_on_continuation(&mut self, headers: &[&LaidRow], block: usize) {
        if self.headers_leave_room(headers) {
            self.place_headers(headers, block);
        }
    }

    /// Draws one wrapped row. If it overflows the page, only the lines that
    /// fit are drawn and the remainder continues on the next page (with the
    /// repeated headers), preserving every cell line at its column x.
    fn place_row(&mut self, row: &LaidRow, block: usize, headers: &[&LaidRow]) {
        let mut next_line = 0usize;
        while next_line < row.line_count {
            let start_y = self.cursor();
            let mut available = self.lines_fitting(start_y);
            if available == 0 {
                if !self.page_is_empty() {
                    self.start_page();
                    self.repeat_headers_on_continuation(headers, block);
                    continue;
                }
                // Degenerate bounds with no room for a line still make progress.
                available = 1;
            }
            let remaining = row.line_count - next_line;
            let take = remaining.min(available);
            self.draw_row_slice(row, next_line, take, start_y, block);
            next_line += take;
            let mut cursor = start_y - take as f32 * TABLE_LEADING;
            let finished = next_line >= row.line_count;
            if finished {
                cursor -= ROW_PADDING;
            }
            self.set_cursor(cursor);
            if !finished {
                self.start_page();
                self.repeat_headers_on_continuation(headers, block);
            }
        }
    }

    /// Number of cell lines that fit after `start_y`, accounting for the row's
    /// bottom padding so a whole row fits exactly when its height does.
    fn lines_fitting(&self, start_y: f32) -> usize {
        let room = start_y - self.content_bottom() - ROW_PADDING;
        if room < 0.0 {
            return 0;
        }
        (room / TABLE_LEADING).floor() as usize
    }

    fn draw_row_slice(
        &mut self,
        row: &LaidRow,
        start_line: usize,
        count: usize,
        start_y: f32,
        block: usize,
    ) {
        for cell in &row.cells {
            for offset in 0..count {
                let Some(content) = cell.lines.get(start_line + offset) else {
                    continue;
                };
                let y = start_y - offset as f32 * TABLE_LEADING;
                self.push_at(Line {
                    x: cell.x,
                    y,
                    size: TABLE_SIZE,
                    segments: vec![Segment {
                        text: content.clone(),
                        bold: row.header,
                        italic: false,
                        mono: false,
                    }],
                    width: measure(content, TABLE_SIZE, row.header, false),
                    link: None,
                    tag: Some(if row.header { Tag::Th } else { Tag::Td }),
                    block,
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "table_tests.rs"]
mod table_tests;
