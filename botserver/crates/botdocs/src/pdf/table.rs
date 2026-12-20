//! Tables: model, column sizing, cell wrapping and paginated placement.
//!
//! A table is laid out as one *visual* line per cell line, each cell drawn at
//! its column's x position. The header row is repeated at the top of every page
//! the table continues on. A row that fits whole is moved to a new page when it
//! does not fit the remaining space; a row taller than a whole page is split
//! line by line across pages so no text is dropped (#4209).
//!
//! Cells carry `colspan`/`rowspan` grid geometry, structured paragraph blocks
//! with formatted inline runs, and cell borders that are redrawn on every
//! continuation slice. Later cells keep their own columns instead of shifting
//! left.

use super::blocks::InlineRun;
use super::flow::Layouter;
use super::model::{Line, Rule, Segment, Tag};
pub use super::table_cells::{CellBlock, CellBlockKind};
use super::table_cells::{CellLine, TABLE_LEADING, TABLE_SIZE};
pub(crate) use super::table_cells::{wrap_cell_blocks, ROW_PADDING};
#[cfg(test)]
pub(crate) use super::table_cells::wrap_cell;
use super::table_grid::{grid, PlacedCell, MAX_SPAN};
pub(crate) use super::table_grid::column_widths;

/// One table cell with its HTML merge geometry and structured content.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableCell {
    /// Plain text flattened from `blocks` (column sizing and compatibility).
    pub text: String,
    /// Structured paragraph/list/quote/code blocks with formatted runs.
    pub blocks: Vec<CellBlock>,
    pub colspan: usize,
    pub rowspan: usize,
}

impl Default for TableCell {
    fn default() -> Self {
        Self {
            text: String::new(),
            blocks: Vec::new(),
            colspan: 1,
            rowspan: 1,
        }
    }
}

fn plain_blocks(text: &str) -> Vec<CellBlock> {
    if text.is_empty() {
        return Vec::new();
    }
    vec![CellBlock::new(
        CellBlockKind::Paragraph,
        vec![InlineRun {
            text: text.to_string(),
            bold: false,
            italic: false,
            mono: false,
        }],
    )]
}

impl TableCell {
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            blocks: plain_blocks(&text),
            text,
            colspan: 1,
            rowspan: 1,
        }
    }

    pub fn spanning(text: impl Into<String>, colspan: usize, rowspan: usize) -> Self {
        let text = text.into();
        Self {
            blocks: plain_blocks(&text),
            text,
            colspan: colspan.clamp(1, MAX_SPAN),
            rowspan: rowspan.clamp(1, MAX_SPAN),
        }
    }

    pub fn set_blocks(&mut self, blocks: Vec<CellBlock>) {
        self.text = blocks
            .iter()
            .map(CellBlock::text)
            .collect::<Vec<_>>()
            .join("\n");
        self.blocks = blocks;
    }
}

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

impl Table {
    pub fn column_count(&self) -> usize {
        grid(self).columns
    }

    pub fn header_row(&self) -> Option<&TableRow> {
        self.rows.iter().find(|row| row.header)
    }
}

/// A cell wrapped to its final column width, ready to draw on any page.
struct LaidCell {
    x: f32,
    width: f32,
    lines: Vec<CellLine>,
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

fn lay_row(row: &TableRow, placed: &[PlacedCell<'_>], widths: &[f32], margin: f32) -> LaidRow {
    let mut cells = Vec::with_capacity(placed.len());
    let mut line_count = 0usize;
    for item in placed {
        let x = margin + widths.iter().take(item.column).sum::<f32>();
        let width = widths
            .iter()
            .skip(item.column)
            .take(item.colspan)
            .sum::<f32>();
        let lines = if item.cell.blocks.is_empty() && !item.cell.text.is_empty() {
            wrap_cell_blocks(&plain_blocks(&item.cell.text), width, row.header)
        } else {
            wrap_cell_blocks(&item.cell.blocks, width, row.header)
        };
        line_count = line_count.max(lines.len());
        cells.push(LaidCell { x, width, lines });
    }
    LaidRow {
        header: row.header,
        cells,
        line_count: line_count.max(1),
    }
}

impl Layouter {
    /// Lays a table out at the current cursor, repeating its header rows on
    /// every page it continues on, splitting oversized rows line by line and
    /// keeping the designated header with the first body row.
    pub(crate) fn add_table(&mut self, table: &Table, block: usize) {
        let layout = grid(table);
        if layout.columns == 0 {
            return;
        }
        let widths = column_widths(table, self.content_width());
        let laid: Vec<LaidRow> = table
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                lay_row(row, &layout.rows[index], &widths, self.content_left())
            })
            .collect();
        let header_indices: Vec<usize> = laid
            .iter()
            .enumerate()
            .filter_map(|(index, row)| row.header.then_some(index))
            .collect();
        let body_height = self.content_top() - self.content_bottom();
        let leading_headers = laid.iter().take_while(|row| row.header).count();
        if leading_headers > 0 && !self.page_is_empty() {
            let headers_height: f32 = laid
                .iter()
                .take(leading_headers)
                .map(LaidRow::height)
                .sum();
            let first_body_height = laid.get(leading_headers).map(LaidRow::height).unwrap_or(0.0);
            let needed = headers_height + first_body_height;
            let pair_moves = laid.get(leading_headers).is_some()
                && needed <= body_height
                && self.cursor() - needed < self.content_bottom();
            let header_alone =
                self.cursor() - headers_height - self.content_bottom()
                    < TABLE_LEADING + ROW_PADDING;
            if pair_moves || header_alone {
                self.start_page();
            }
        }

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
    /// repeated headers), preserving every cell line at its column x and
    /// redrawing the cell borders on each slice.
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
            let finished = next_line + take >= row.line_count;
            self.draw_row_slice(row, next_line, take, start_y, block, finished);
            next_line += take;
            let mut cursor = start_y - take as f32 * TABLE_LEADING;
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
        finished: bool,
    ) {
        let top = (start_y + TABLE_SIZE).min(self.content_top());
        let border_height =
            count as f32 * TABLE_LEADING + if finished { ROW_PADDING } else { 0.0 };
        for cell in &row.cells {
            self.push_rule(Rule {
                x: cell.x,
                y: top - border_height,
                width: cell.width,
                height: border_height,
                stroke: 0.5,
            });
        }
        for offset in 0..count {
            let y = start_y - offset as f32 * TABLE_LEADING;
            for cell in &row.cells {
                let Some(content) = cell.lines.get(start_line + offset) else {
                    continue;
                };
                let segments = if content.segments.is_empty() {
                    vec![Segment {
                        text: String::new(),
                        bold: row.header,
                        italic: false,
                        mono: false,
                    }]
                } else {
                    content.segments.clone()
                };
                self.push_at(Line {
                    x: cell.x,
                    y,
                    size: TABLE_SIZE,
                    width: content.width(),
                    segments,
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

#[cfg(test)]
#[path = "table_tests_more.rs"]
mod table_tests_more;

#[cfg(test)]
#[path = "table_raster_tests.rs"]
mod table_raster_tests;
