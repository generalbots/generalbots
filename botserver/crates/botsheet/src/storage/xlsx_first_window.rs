//! #3701 — bounded first-viewport read for large XLSX workbooks.
//!
//! Opening a Drive workbook used to build the complete umya DOM and the full
//! `"row,col" -> CellData` map before a single viewport could paint. A 50 MB
//! package therefore had to materialise every sheet before the first frame.
//!
//! This module answers only the requested rectangle. It streams
//! `xl/worksheets/sheetN.xml`, stops at the first row past the window, ignores
//! columns past the window and then reads only the shared-string entries those
//! cells reference. Memory and work are bounded by the window, not the workbook.
//!
//! The reply carries a truthful `truncated`/`continuation` marker: a preview is
//! never presented as a complete workbook.

use crate::types::{CellData, Spreadsheet, Worksheet};
use chrono::Utc;
use std::collections::HashMap;
use std::io::{BufReader, Read};

#[path = "xlsx_first_window_book.rs"]
mod book;
#[path = "xlsx_first_window_scan.rs"]
mod scan;
#[path = "xlsx_first_window_skip.rs"]
mod skip;
#[path = "xlsx_first_window_strings.rs"]
mod strings;
#[path = "xlsx_first_window_xml.rs"]
mod xml;

use book::{open_archive, read_workbook_meta};
use scan::scan_worksheet;
use skip::SkipOutcome;
use strings::fill_shared_strings;

/// Visible rows in the initial preview (matches the client's first viewport).
pub const FIRST_WINDOW_ROWS: u32 = 60;
/// Visible columns in the initial preview.
pub const FIRST_WINDOW_COLS: u32 = 32;
/// Hard ceiling for one bounded window (same shape as `/window`).
pub const MAX_WINDOW_ROWS: u32 = 1_000;
/// Hard ceiling for one bounded window (same shape as `/window`).
pub const MAX_WINDOW_COLS: u32 = 256;
/// Cells the streaming scan may inspect before it stops with a marker. A
/// hostile sheet with millions of columns cannot turn one preview into a full
/// scan.
const MAX_SCAN_CELLS: u32 = 250_000;
/// Per-cell text ceiling for a preview cell.
const MAX_CELL_TEXT: usize = 64 * 1024;
/// Maximum cells materialised per worksheet by the full parser (#2530).
pub(crate) const MAX_IMPORT_CELLS_PER_SHEET: usize = 250_000;
/// #4180 — Drive open switches to the bounded first-viewport preview as soon
/// as a sheet is larger than a responsive first paint allows. These are
/// deliberately far below the full-import refusal caps: a 50,000-row narrow
/// workbook stays under the 250k-cell import limit yet still takes tens of
/// seconds to materialise, persist and ship as one JSON document.
pub(crate) const PREVIEW_MAX_ROWS: u64 = 10_000;
pub(crate) const PREVIEW_MAX_CELLS: u64 = 200_000;
/// Marker stored only on the in-memory preview session, never in a response.
pub const PREVIEW_ACL_KEY: &str = "__gb_first_viewport_preview";

/// A validated, 0-based inclusive A1 rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XlsxWindowRange {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

impl XlsxWindowRange {
    /// The first screenful: 60 rows by 32 columns.
    #[must_use]
    pub fn first_viewport() -> Self {
        Self {
            start_row: 0,
            start_col: 0,
            end_row: FIRST_WINDOW_ROWS - 1,
            end_col: FIRST_WINDOW_COLS - 1,
        }
    }

    /// Rejects reversed or oversized rectangles instead of scanning them.
    #[must_use]
    pub fn bounded(
        start_row: u32,
        start_col: u32,
        end_row: u32,
        end_col: u32,
    ) -> Option<Self> {
        if start_row > end_row || start_col > end_col {
            return None;
        }
        let rows = end_row.checked_sub(start_row)?.checked_add(1)?;
        let cols = end_col.checked_sub(start_col)?.checked_add(1)?;
        if rows > MAX_WINDOW_ROWS {
            return None;
        }
        if cols > MAX_WINDOW_COLS {
            return None;
        }
        Some(Self {
            start_row,
            start_col,
            end_row,
            end_col,
        })
    }
}

/// One sheet as workbook.xml declares it (name and visibility only).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkbookSheet {
    pub name: String,
    pub state: Option<String>,
}

/// Where the requested window stops and what comes next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowContinuation {
    pub next_row: Option<u32>,
    pub next_col: Option<u32>,
}

/// The bounded answer for one viewport.
#[derive(Debug, Clone)]
pub struct XlsxFirstWindow {
    pub worksheet_index: usize,
    pub worksheet_name: String,
    pub sheets: Vec<WorkbookSheet>,
    pub cells: HashMap<String, CellData>,
    pub truncated: bool,
    /// True when the server stopped on a scan budget before it could finish
    /// the requested rectangle. A pending window is not an empty region: the
    /// client must retry instead of caching it as a complete blank tile.
    pub pending: bool,
    pub continuation: WindowContinuation,
    pub rows_examined: u32,
    pub cells_examined: u32,
    pub shared_strings_examined: usize,
}

impl XlsxFirstWindow {
    #[must_use]
    pub fn complete(&self) -> bool {
        !self.truncated && !self.pending
    }

    /// Stable wire state for the preview/window response.
    #[must_use]
    pub fn status(&self) -> &'static str {
        if self.pending {
            "pending"
        } else if self.truncated {
            "partial"
        } else {
            "complete"
        }
    }
}

/// True when a workbook must take the preview path instead of the full parser.
///
/// The decision is content-free: compressed bytes, a bounded row/cell scan and
/// the import caps. Oversized workbooks (including narrow 50,000-row sheets
/// below the hard import caps) take the bounded preview, while small workbooks
/// keep the full import so formulas and export retain their existing path.
pub fn needs_first_window(bytes: &[u8], max_bytes: u64, max_rows: u64) -> Result<bool, String> {
    if bytes.len() as u64 > max_bytes {
        return Ok(true);
    }
    let preview_rows = max_rows.min(PREVIEW_MAX_ROWS);
    let preview_cells = (MAX_IMPORT_CELLS_PER_SHEET as u64).min(PREVIEW_MAX_CELLS);
    book::exceeds_row_or_cell_cap(bytes, preview_rows, preview_cells)
}

/// The full import uses the same streaming row and per-sheet cell guard as Drive open.
pub(crate) fn check_full_grid(bytes: &[u8], max_rows: u64) -> Result<(), String> {
    if book::exceeds_row_or_cell_cap(bytes, max_rows, MAX_IMPORT_CELLS_PER_SHEET as u64)? {
        return Err(format!(
            "workbook exceeds the {max_rows} row or {MAX_IMPORT_CELLS_PER_SHEET} cell-per-worksheet import limit. Split the workbook or export a smaller range"
        ));
    }
    Ok(())
}

/// Reads only the requested rectangle from an XLSX/XLSM package.
pub fn read_first_window(
    bytes: &[u8],
    sheet_index: usize,
    range: XlsxWindowRange,
) -> Result<XlsxFirstWindow, String> {
    let range = XlsxWindowRange::bounded(
        range.start_row,
        range.start_col,
        range.end_row,
        range.end_col,
    )
    .ok_or_else(|| "window range is reversed or exceeds the window budget".to_string())?;
    let meta = read_workbook_meta(bytes)?;
    let sheet = meta
        .sheets
        .get(sheet_index)
        .ok_or_else(|| format!("worksheet {sheet_index} is outside this workbook"))?;
    let part = meta
        .parts
        .get(sheet_index)
        .cloned()
        .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", sheet_index + 1));
    let worksheet_name = sheet.name.clone();

    let mut cells: HashMap<String, CellData> = HashMap::new();
    let mut shared_refs: Vec<(String, usize)> = Vec::new();
    let mut stats = ScanStats::default();

    let skipped_scan = {
        let mut archive = open_archive(bytes)?;
        let entry = archive
            .by_name(&part)
            .map_err(|e| format!("worksheet part {part} is missing: {e}"))?;
        let mut reader = BufReader::new(entry);
        if range.start_row == 0 {
            scan_worksheet(
                reader,
                range,
                &mut cells,
                &mut shared_refs,
                &mut stats,
            )?;
            true
        } else {
            match skip::skip_rows_before(&mut reader, range.start_row)? {
                SkipOutcome::Found { prefix, skipped } => {
                    let combined =
                        BufReader::new(std::io::Cursor::new(prefix).chain(reader));
                    scan_worksheet(
                        combined,
                        range,
                        &mut cells,
                        &mut shared_refs,
                        &mut stats,
                    )?;
                    stats.rows_examined = stats.rows_examined.saturating_add(skipped);
                    true
                }
                SkipOutcome::PastEnd { skipped } => {
                    stats.rows_examined = stats.rows_examined.saturating_add(skipped);
                    true
                }
                SkipOutcome::NeedsFullScan => false,
            }
        }
    };
    if !skipped_scan {
        let mut archive = open_archive(bytes)?;
        let entry = archive
            .by_name(&part)
            .map_err(|e| format!("worksheet part {part} is missing: {e}"))?;
        scan_worksheet(
            BufReader::new(entry),
            range,
            &mut cells,
            &mut shared_refs,
            &mut stats,
        )?;
    }

    let (shared_strings_examined, shared_pending, shared_text_truncated) =
        fill_shared_strings(bytes, &mut cells, &shared_refs)?;

    let pending = stats.scan_budget_hit || shared_pending;
    let truncated = stats.has_more_rows
        || stats.has_more_cols
        || pending
        || stats.text_truncated
        || shared_text_truncated;
    let next_row = if pending {
        Some(stats.stopped_row.unwrap_or(range.start_row))
    } else if stats.has_more_rows {
        Some(range.end_row.saturating_add(1))
    } else {
        None
    };
    Ok(XlsxFirstWindow {
        worksheet_index: sheet_index,
        worksheet_name,
        sheets: meta.sheets,
        cells,
        truncated,
        pending,
        continuation: WindowContinuation {
            next_row,
            next_col: if stats.has_more_cols {
                Some(range.end_col.saturating_add(1))
            } else {
                None
            },
        },
        rows_examined: stats.rows_examined,
        cells_examined: stats.cells_examined,
        shared_strings_examined,
    })
}

/// Builds a `Spreadsheet` whose first worksheet holds only the preview window.
/// Every other worksheet is present by name (so a save cannot drop it) but
/// empty (the source package preserves its cells on a passthrough write).
pub fn build_preview_sheet(
    bytes: Vec<u8>,
    range: XlsxWindowRange,
    sheet_id: String,
    name: String,
    owner_id: String,
    bucket: String,
    path: String,
) -> Result<(Spreadsheet, XlsxFirstWindow), String> {
    let window = read_first_window(&bytes, 0, range)?;
    let mut worksheets = Vec::with_capacity(window.sheets.len());
    for (index, sheet) in window.sheets.iter().enumerate() {
        let mut worksheet = Worksheet::default();
        worksheet.name = sheet.name.clone();
        worksheet.sheet_state = sheet.state.clone();
        if index == window.worksheet_index {
            worksheet.data = window.cells.clone();
        }
        worksheets.push(worksheet);
    }
    let sheet = Spreadsheet {
        id: sheet_id,
        name,
        owner_id,
        worksheets,
        created_at: Utc::now(),
        updated_at: Utc::now(),
        named_ranges: None,
        external_links: None,
        source_bucket: Some(bucket),
        source_path: Some(path),
        source_bytes: Some(bytes),
        acl: HashMap::new(),
    };
    Ok((sheet, window))
}

/// Marks the in-memory session as a bounded preview. The marker never reaches
/// the client: it only tells `/window` to stream and `/save` to refuse a
/// snapshot that would look complete.
pub fn mark_preview(sheet: &mut Spreadsheet) {
    sheet
        .acl
        .insert(PREVIEW_ACL_KEY.to_string(), "first-viewport".to_string());
}

#[must_use]
pub fn is_preview_sheet(sheet: &Spreadsheet) -> bool {
    sheet.acl.contains_key(PREVIEW_ACL_KEY)
}

/// Removes the server-only marker and any retained source package from a
/// response. Every open response is metadata + cells only: the base64 source
/// stays in the persisted/session model for save-back, never on the wire.
pub fn strip_preview_details(sheet: &mut Spreadsheet) {
    sheet.acl.remove(PREVIEW_ACL_KEY);
    sheet.source_bytes = None;
}

#[derive(Default)]
pub(super) struct ScanStats {
    rows_examined: u32,
    cells_examined: u32,
    has_more_rows: bool,
    has_more_cols: bool,
    scan_budget_hit: bool,
    text_truncated: bool,
    stopped_row: Option<u32>,
}

#[cfg(test)]
#[path = "xlsx_first_window_tests.rs"]
mod tests;
#[cfg(test)]
#[path = "xlsx_first_window_deep_tests.rs"]
mod deep_tests;
