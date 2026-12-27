//! #2435 — Bounded windowed reads: populated A1 cells plus version/ETag; the
//! parser caps spans so hostile queries cannot allocate an unbounded grid.

use crate::auth::{resolve_user_id, SheetError, SheetUser};
use crate::scale::{
    plan_window, CellRect, FetchTile, MemoryBudget, WindowPlanRequest, WorkbookTier,
};
use crate::state::SheetState;
use crate::ui_fragments::Lang;
use axum::{
    extract::{Extension, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use botsheet_core::engine::formats::{self, NumberLocale};
use botsheet_core::types::{CellData, Worksheet};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

/// Absolute Excel column ceiling (XFD is column 16_384).
const MAX_EXCEL_COL: u32 = 16_384;
/// Absolute Excel row ceiling (1_048_576 rows).
const MAX_EXCEL_ROW: u32 = 1_048_576;
/// Maximum rows in one window. Bounds the server-side scan loop.
pub(crate) const MAX_WINDOW_ROWS: u32 = 1_000;
/// Maximum columns in one window. Bounds the server-side scan loop.
pub(crate) const MAX_WINDOW_COLS: u32 = 256;

/// A validated, 0-based inclusive A1 rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRange {
    pub start_row: u32,
    pub start_col: u32,
    pub end_row: u32,
    pub end_col: u32,
}

/// Parses one `A1`-style reference into 0-based `(row, col)`.
fn parse_a1_ref(reference: &str) -> Option<(u32, u32)> {
    let digit_index = reference
        .char_indices()
        .find(|(_, ch)| ch.is_ascii_digit())
        .map(|(index, _)| index)?;
    let (col_part, row_part) = reference.split_at(digit_index);
    if col_part.is_empty() || col_part.len() > 3 {
        return None;
    }
    let mut col: u32 = 0;
    for byte in col_part.bytes() {
        let letter = byte.to_ascii_uppercase();
        if !letter.is_ascii_uppercase() {
            return None;
        }
        col = col
            .checked_mul(26)?
            .checked_add((letter - b'A') as u32 + 1)?;
    }
    if col == 0 || col > MAX_EXCEL_COL {
        return None;
    }
    if row_part.is_empty() || row_part.len() > 7 {
        return None;
    }
    let one_based_row: u32 = row_part.parse().ok()?;
    if one_based_row == 0 || one_based_row > MAX_EXCEL_ROW {
        return None;
    }
    Some((one_based_row - 1, col - 1))
}

/// Pure range parser: validates `A1:Z200` syntax and caps the span so a single
/// request can never scan more than [`MAX_WINDOW_ROWS`] × [`MAX_WINDOW_COLS`]
/// cells. Returns `None` for every malformed, reversed or oversized range.
pub fn parse_window_range(input: &str) -> Option<WindowRange> {
    let mut parts = input.trim().split(':');
    let start = parts.next()?;
    let end = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let (start_row, start_col) = parse_a1_ref(start)?;
    let (end_row, end_col) = parse_a1_ref(end)?;
    WindowRange::bounded(start_row, start_col, end_row, end_col)
}

impl WindowRange {
    pub(super) fn bounded(start_row: u32, start_col: u32, end_row: u32, end_col: u32) -> Option<Self> {
        if end_row >= MAX_EXCEL_ROW || end_col >= MAX_EXCEL_COL
            || end_row.checked_sub(start_row)? >= MAX_WINDOW_ROWS
            || end_col.checked_sub(start_col)? >= MAX_WINDOW_COLS
        {
            return None;
        }
        Some(Self { start_row, start_col, end_row, end_col })
    }
}

/// Predicate form of [`parse_window_range`], for guards and tests.
pub fn is_valid_window_range(input: &str) -> bool {
    parse_window_range(input).is_some()
}

/// Collect populated cells of planner-produced tiles in `"row,col"` key form,
/// applying number formats for display (`typed` stays raw).
fn collect_tile_cells(
    worksheet: &Worksheet,
    tiles: &[CellRect],
    locale: NumberLocale,
) -> HashMap<String, CellData> {
    let mut cells: HashMap<String, CellData> = HashMap::new();
    for rect in tiles {
        for row in rect.first_row..=rect.last_row {
            for col in rect.first_col..=rect.last_col {
                let key = format!("{row},{col}");
                if let Some(cell) = worksheet.data.get(&key) {
                    let mut cell = cell.clone();
                    if let (Some(typed), Some(code)) = (cell.typed.as_ref(), cell.format.as_deref())
                    {
                        cell.value = Some(formats::display_cell_locale(typed, Some(code), locale));
                    }
                    cells.insert(key, cell);
                }
            }
        }
    }
    cells
}

/// Single-rectangle form used by the pure range tests.
#[cfg(test)]
fn collect_window_cells(
    worksheet: &Worksheet,
    range: WindowRange,
    locale: NumberLocale,
) -> HashMap<String, CellData> {
    let rect = CellRect {
        first_row: range.start_row,
        first_col: range.start_col,
        last_row: range.end_row,
        last_col: range.end_col,
    };
    collect_tile_cells(worksheet, &[rect], locale)
}

/// Partition a validated range into budgeted fetch tiles. A worksheet has no
/// dimension record, so its bounds are Excel's limits and clamping drops no
/// requested cell; the planner still enforces tile geometry and the tile cap.
fn bounded_window_tiles(range: WindowRange) -> Result<Vec<FetchTile>, SheetError> {
    let rect = CellRect {
        first_row: range.start_row,
        first_col: range.start_col,
        last_row: range.end_row,
        last_col: range.end_col,
    };
    // Large tier's 1000x256 tile matches the handler caps: one tile per valid
    // range, so collected cells stay identical to the previous direct scan.
    let budget = MemoryBudget::for_tier(WorkbookTier::Large);
    let request = WindowPlanRequest {
        requested: rect,
        viewport: rect,
        sheet_bounds: CellRect {
            first_row: 0,
            first_col: 0,
            last_row: MAX_EXCEL_ROW - 1,
            last_col: MAX_EXCEL_COL - 1,
        },
    };
    plan_window(&request, &budget).map_err(|error| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Window range exceeds the sheet window budget",
                "detail": error.to_string(),
            })),
        )
    })
}

#[derive(Debug, Deserialize)]
pub struct WindowQuery {
    pub range: Option<String>,
    #[serde(default)]
    pub sheet: Option<usize>,
    #[serde(default)]
    pub viewport_width: Option<f64>,
    #[serde(default)]
    pub viewport_height: Option<f64>,
    #[serde(default)]
    pub zoom: Option<f64>,
    #[serde(default)]
    pub scroll_x: Option<f64>,
    #[serde(default)]
    pub scroll_y: Option<f64>,
    #[serde(default)]
    pub font_family: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
    #[serde(default)]
    pub margin_rows: Option<u32>,
    #[serde(default)]
    pub margin_cols: Option<u32>,
    #[serde(default)]
    pub max_rows: Option<u32>,
    #[serde(default)]
    pub max_cols: Option<u32>,
    #[serde(default)]
    pub sheet_rows: Option<u32>,
    #[serde(default)]
    pub sheet_cols: Option<u32>,
    #[serde(default)]
    pub hit_x: Option<f64>,
    #[serde(default)]
    pub hit_y: Option<f64>,
}

impl WindowQuery {
    fn viewport_query(&self) -> crate::viewport_adapter::SheetViewportQuery {
        crate::viewport_adapter::SheetViewportQuery {
            viewport_width: self.viewport_width,
            viewport_height: self.viewport_height,
            zoom: self.zoom,
            scroll_x: self.scroll_x,
            scroll_y: self.scroll_y,
            font_family: self.font_family.clone(),
            font_size: self.font_size,
            margin_rows: self.margin_rows,
            margin_cols: self.margin_cols,
            max_rows: self.max_rows,
            max_cols: self.max_cols,
            sheet_rows: self.sheet_rows,
            sheet_cols: self.sheet_cols,
            hit_x: self.hit_x,
            hit_y: self.hit_y,
        }
    }
}

fn viewport_error(error: crate::viewport_adapter::SheetViewportError) -> SheetError {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({
            "error": "Invalid viewport request",
            "code": "sheet_viewport_invalid",
            "detail": error.to_string(),
        })),
    )
}

/// Builds an ETag that changes on every edit (session version) and survives a
/// session reload (`updated_at` from the persisted workbook).
fn window_etag(updated_at_millis: i64, version: u64) -> Result<(String, HeaderValue), SheetError> {
    let etag = format!("\"{updated_at_millis}-{version}\"");
    match HeaderValue::from_str(&etag) {
        Ok(value) => Ok((etag, value)),
        Err(_) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Failed to build ETag" })),
        )),
    }
}

pub async fn handle_sheet_window(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: HeaderMap,
    Path(sheet_id): Path<String>,
    Query(query): Query<WindowQuery>,
) -> Result<Response, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let viewport_query = query.viewport_query();

    let raw_range = query.range.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "range query parameter is required" })),
        )
    })?;
    let range = parse_window_range(&raw_range).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Invalid window range",
                "detail": format!(
                    "expected A1:Z200 syntax, at most {MAX_WINDOW_ROWS} rows and \
                     {MAX_WINDOW_COLS} columns"
                ),
            })),
        )
    })?;

    // Tenant scoping: the session is keyed by user id and `get_or_load`
    // refuses anyone who cannot read the workbook (#2127).
    let session = state
        .sessions
        .get_or_load(&state, &user_id, &sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let locale = Lang::from_headers(&headers).number_locale();
    let sheet = session.sheet.read().await;
    // #2459 — workbook memory gauge; the hook hashes sheet_id to an opaque label.
    botcore::shared::analytics::track_office_workbook_memory(
        state.metrics_collector.as_ref(),
        &sheet_id,
        crate::handlers::admission::sheet_payload_bytes(&sheet),
    )
    .await;
    let sheet_index = query.sheet.unwrap_or(0);
    let worksheet = sheet.worksheets.get(sheet_index).ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        )
    })?;

    let version = session.version.load(Ordering::SeqCst);
    let (etag, etag_value) = window_etag(sheet.updated_at.timestamp_millis(), version)?;

    if let Some(requested) = headers.get(header::IF_NONE_MATCH) {
        if let Ok(value) = requested.to_str() {
            if value.trim() == etag {
                let mut response = StatusCode::NOT_MODIFIED.into_response();
                response.headers_mut().insert(header::ETAG, etag_value);
                return Ok(response);
            }
        }
    }

    // #3701 — a preview session holds only the first viewport in memory. Answer
    // later rectangles by streaming the source package instead of pretending
    // the bounded model is complete. The reply names its continuation.
    #[cfg(feature = "xlsx")]
    if crate::storage::xlsx_first_window::is_preview_sheet(&sheet) {
        let source = sheet.source_bytes.as_deref().ok_or_else(|| {
            (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "This preview has no retained source package",
                    "code": "sheet_preview_source_missing",
                })),
            )
        })?;
        let preview_range = crate::storage::xlsx_first_window::XlsxWindowRange {
            start_row: range.start_row,
            start_col: range.start_col,
            end_row: range.end_row,
            end_col: range.end_col,
        };
        let window = crate::storage::xlsx_first_window::read_first_window(
            source,
            sheet_index,
            preview_range,
        )
        .map_err(|error| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "error": "The first-viewport preview could not read this window",
                    "code": "sheet_preview_window_failed",
                    "detail": error,
                })),
            )
        })?;
        let body = serde_json::json!({
            "id": sheet_id,
            "worksheet": sheet_index,
            "worksheet_name": window.worksheet_name,
            "range": raw_range,
            "version": version,
            "cells": window.cells,
            "complete": window.complete(),
            "truncated": window.truncated,
            "pending": window.pending,
            "status": window.status(),
            "continuation": {
                "next_row": window.continuation.next_row,
                "next_col": window.continuation.next_col,
            },
            "rows_examined": window.rows_examined,
            "cells_examined": window.cells_examined,
            "shared_strings_examined": window.shared_strings_examined,
        });
        let mut response = Json(body).into_response();
        response.headers_mut().insert(header::ETAG, etag_value);
        return Ok(response);
    }

    let requested_viewport = viewport_query.into_request().map_err(viewport_error)?;
    let viewport_geometry = match requested_viewport {
        Some(request) => Some(
            crate::viewport_adapter::worksheet_viewport_geometry(worksheet, &request, locale)
                .map_err(viewport_error)?,
        ),
        None => None,
    };
    let tiles = bounded_window_tiles(range)?;
    let rects: Vec<CellRect> = tiles.iter().map(|tile| tile.rect).collect();
    let cells = collect_tile_cells(worksheet, &rects, locale);
    let mut body = serde_json::json!({
        "id": sheet_id,
        "worksheet": sheet_index,
        "worksheet_name": worksheet.name,
        "range": raw_range,
        "version": version,
        "cells": cells,
    });
    if let Some(geometry) = viewport_geometry {
        if let Ok(value) = serde_json::to_value(&geometry) {
            if let Some(map) = body.as_object_mut() {
                map.insert("viewport_geometry".to_string(), value);
            }
        }
    }
    let mut response = Json(body).into_response();
    response.headers_mut().insert(header::ETAG, etag_value);
    Ok(response)
}

#[cfg(test)]
#[path = "window_tests.rs"]
mod tests;
