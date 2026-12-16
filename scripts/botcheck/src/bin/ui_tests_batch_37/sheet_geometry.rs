use serde_json::Value;
use std::collections::HashMap;

use super::cell_cache::CellCache;

pub const DEFAULT_ROWS: i64 = 60;
pub const DEFAULT_COLS: i64 = 32;
pub const MAX_PRIME_CELLS: i64 = 20000;
pub const MAX_VISIBLE_ROWS: i64 = 60;
pub const OVERSCAN: i64 = 5;
pub const ROW_HEIGHT: i64 = 24;
pub const COL_WIDTH: i64 = 96;
pub const HEADER_WIDTH: i64 = 48;
pub const DEFAULT_TOTAL_ROWS: i64 = 1048576;
pub const DEFAULT_TOTAL_COLS: i64 = 16384;

#[derive(Clone, Debug)]
pub struct Worksheet {
    pub name: String,
    pub data: HashMap<String, Value>,
}

#[derive(Clone, Debug)]
pub struct SheetBook {
    pub id: String,
    pub name: String,
    pub worksheets: Vec<Worksheet>,
}

#[derive(Clone, Debug)]
pub struct Viewport {
    pub rows_start: i64,
    pub rows_end: i64,
    pub cols_start: i64,
    pub cols_end: i64,
}

#[derive(Clone, Debug)]
pub struct PrimeMetrics {
    pub worksheet_index: usize,
    pub range: String,
    pub viewport: Viewport,
    pub scanned: usize,
    pub materialized: usize,
    pub area: i64,
    pub bytes: usize,
    pub capped: bool,
}

pub fn col_name(index: i64) -> String {
    let mut n = index + 1;
    let mut text = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        let ch = char::from_u32(65 + rem as u32).unwrap_or('A');
        text.insert(0, ch);
        n = (n - 1) / 26;
    }
    text
}

pub fn clamp_span(start: i64, end: Option<i64>, limit: i64) -> (i64, i64) {
    let first = std::cmp::max(0, start);
    let mut last = match end {
        Some(value) => std::cmp::max(first + 1, value),
        None => first + limit,
    };
    if last - first > limit {
        last = first + limit;
    }
    (first, last)
}

pub fn viewport_of(rows: (i64, i64), cols: (i64, i64)) -> Viewport {
    let (row_start, row_end) = if rows.1 <= rows.0 {
        (0, DEFAULT_ROWS)
    } else {
        (rows.0, rows.1)
    };
    let (col_start, col_end) = if cols.1 <= cols.0 {
        (0, DEFAULT_COLS)
    } else {
        (cols.0, cols.1)
    };
    let rows_span = clamp_span(row_start, Some(row_end), DEFAULT_ROWS + 2 * OVERSCAN);
    let cols_span = clamp_span(col_start, Some(col_end), DEFAULT_COLS + 2);
    Viewport {
        rows_start: rows_span.0,
        rows_end: rows_span.1,
        cols_start: cols_span.0,
        cols_end: cols_span.1,
    }
}

pub fn range_label(viewport: &Viewport) -> String {
    format!(
        "{}{}:{}{}",
        col_name(viewport.cols_start),
        viewport.rows_start + 1,
        col_name(viewport.cols_end - 1),
        viewport.rows_end
    )
}

pub fn visible_row_range(scroll_top: i64, viewport_height: i64, total_rows: i64) -> (i64, i64) {
    let start = std::cmp::max(0, scroll_top / ROW_HEIGHT - OVERSCAN);
    let mut end = start;
    let mut h = 0;
    let mut row = start;
    while row < total_rows && h < viewport_height {
        h += ROW_HEIGHT;
        row += 1;
        end = row + 1;
    }
    end = std::cmp::min(total_rows, end + OVERSCAN);
    (start, end)
}

pub fn visible_col_range(scroll_left: i64, viewport_width: i64, total_cols: i64) -> (i64, i64) {
    let view_left = scroll_left + HEADER_WIDTH;
    let view_right = view_left + viewport_width;
    let mut lo = 0;
    let mut hi = total_cols - 1;
    let mut start = 0;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        if HEADER_WIDTH + mid * COL_WIDTH < view_left {
            start = mid;
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    start = std::cmp::max(0, start);
    let mut end = start + 1;
    let mut col = start;
    while col < total_cols {
        if HEADER_WIDTH + col * COL_WIDTH <= view_right {
            end = col + 1;
            col += 1;
        } else {
            break;
        }
    }
    (start, std::cmp::min(total_cols, end))
}

pub fn worksheet_at(book: &SheetBook, index: usize) -> Option<&Worksheet> {
    if book.worksheets.is_empty() {
        return None;
    }
    book.worksheets.get(index).or_else(|| book.worksheets.first())
}

pub fn read_cell(data: &HashMap<String, Value>, row: i64, col: i64) -> Option<(String, Value)> {
    let key = format!("{row},{col}");
    if let Some(cell) = data.get(&key) {
        return Some((key, cell.clone()));
    }
    let a1 = format!("{}{}", col_name(col), row + 1);
    if let Some(cell) = data.get(&a1) {
        return Some((key, cell.clone()));
    }
    None
}

pub fn prime(
    book: &SheetBook,
    cache: &mut CellCache,
    worksheet_index: usize,
    rows: (i64, i64),
    cols: (i64, i64),
    reset: bool,
) -> PrimeMetrics {
    let index = worksheet_index;
    let viewport = viewport_of(rows, cols);
    if reset {
        cache.clear();
    }
    let mut materialized = 0usize;
    let mut scanned = 0usize;
    let row_count = std::cmp::max(0, viewport.rows_end - viewport.rows_start);
    let mut col_count = std::cmp::max(0, viewport.cols_end - viewport.cols_start);
    let capped = row_count * col_count > MAX_PRIME_CELLS;
    let mut adjusted_cols_end = viewport.cols_end;
    if capped {
        col_count = std::cmp::max(1, MAX_PRIME_CELLS / std::cmp::max(1, row_count));
        adjusted_cols_end = viewport.cols_start + col_count;
    }
    if let Some(worksheet) = worksheet_at(book, index) {
        for row in viewport.rows_start..viewport.rows_end {
            for col in viewport.cols_start..adjusted_cols_end {
                scanned += 1;
                if let Some((key, cell)) = read_cell(&worksheet.data, row, col) {
                    cache.apply_server(&key, cell);
                    materialized += 1;
                }
            }
        }
    }
    let final_viewport = Viewport {
        rows_start: viewport.rows_start,
        rows_end: viewport.rows_end,
        cols_start: viewport.cols_start,
        cols_end: adjusted_cols_end,
    };
    PrimeMetrics {
        worksheet_index: index,
        range: range_label(&final_viewport),
        viewport: final_viewport,
        scanned,
        materialized,
        area: row_count * col_count,
        bytes: cache.bytes,
        capped,
    }
}

pub fn covers_first_viewport(sheet: &SheetBook) -> bool {
    !sheet.worksheets.is_empty()
}
