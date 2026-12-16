//! Cell-structure and range-read handlers (split from [`super::cell_ops`]).

use super::range_bounds;
use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::types::{
    CellData, FreezePanesRequest, MergeCellsRequest, MergedCell, RangeRequest, RangeResponse,
    SaveResponse, WorksheetMetaResponse,
};
use crate::ui_fragments::Lang;
use axum::{
    extract::{Extension, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

pub async fn handle_merge_cells(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<MergeCellsRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let merged = MergedCell {
        start_row: req.start_row,
        start_col: req.start_col,
        end_row: req.end_row,
        end_col: req.end_col,
    };

    let merged_cells = worksheet.merged_cells.get_or_insert_with(Vec::new);
    merged_cells.push(merged);

    sheet.updated_at = Utc::now();

    state.sessions.record(
        &session,
        &state,
        &user_id,
        "merge",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "start_row": req.start_row,
            "start_col": req.start_col,
            "end_row": req.end_row,
            "end_col": req.end_col,
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Cells merged".to_string()),
    }))
}

pub async fn handle_unmerge_cells(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<MergeCellsRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    if let Some(ref mut merged_cells) = worksheet.merged_cells {
        merged_cells.retain(|m| {
            !(m.start_row == req.start_row
                && m.start_col == req.start_col
                && m.end_row == req.end_row
                && m.end_col == req.end_col)
        });
    }

    sheet.updated_at = Utc::now();

    state.sessions.record(
        &session,
        &state,
        &user_id,
        "unmerge",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "start_row": req.start_row,
            "start_col": req.start_col,
            "end_row": req.end_row,
            "end_col": req.end_col,
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Cells unmerged".to_string()),
    }))
}

pub async fn handle_freeze_panes(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<FreezePanesRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    worksheet.frozen_rows = Some(req.frozen_rows);
    worksheet.frozen_cols = Some(req.frozen_cols);

    sheet.updated_at = Utc::now();

    state.sessions.record(
        &session,
        &state,
        &user_id,
        "freeze",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "frozen_rows": req.frozen_rows,
            "frozen_cols": req.frozen_cols,
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Panes frozen".to_string()),
    }))
}

pub async fn handle_get_range(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    headers: HeaderMap,
    Json(req): Json<RangeRequest>,
) -> Result<Json<RangeResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let Some(range) = super::window::WindowRange::bounded(
        req.start_row, req.start_col, req.end_row, req.end_col,
    ) else {
        // #3703 — name the rectangle and the limits instead of a bare refusal,
        // so a client that asked for a whole sheet can correct the request. The
        // grid's own scrolling window is far below these caps.
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": format!(
                    "Requested range ({}, {})..=({}, {}) is invalid or too large: a viewport \
                     request serves at most {} rows x {} columns",
                    req.start_row,
                    req.start_col,
                    req.end_row,
                    req.end_col,
                    super::window::MAX_WINDOW_ROWS,
                    super::window::MAX_WINDOW_COLS
                ),
                "code": "sheet_range_too_large",
            })),
        ));
    };

    let session = match state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
    {
        Ok(session) => session,
        Err(_) if req.sheet_id == "current" => {
            // The Sheet app boots an unsaved scratch workbook with the
            // sentinel id "current". It has no Drive object yet, so a plain
            // load 404s and the grid logs a console error on first paint.
            // Give the user an in-memory workbook instead; saves persist it.
            log::debug!("creating in-memory scratch sheet for user {user_id}");
            state
                .sessions
                .insert(
                    &user_id,
                    &req.sheet_id,
                    crate::storage::import::create_new_spreadsheet(&user_id),
                )
                .await
        }
        Err(e) => {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            ))
        }
    };

    let sheet = session.sheet.read().await;

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &sheet.worksheets[req.worksheet_index];
    let locale = Lang::from_headers(&headers).number_locale();

    let mut cells: HashMap<String, CellData> = HashMap::new();
    for row in range.start_row..=range.end_row {
        for col in range.start_col..=range.end_col {
            let key = format!("{},{}", row, col);
            if let Some(cell) = worksheet.data.get(&key) {
                let mut c = cell.clone();
                // Apply the stored number format to the display value while the
                // raw typed value stays available for arithmetic (#785).
                if let (Some(typed), Some(code)) = (c.typed.as_ref(), c.format.as_deref()) {
                    let formatted = botsheet_core::engine::formats::display_cell_locale(
                        typed,
                        Some(code),
                        locale,
                    );
                    // A number format with an empty section (e.g. the common
                    // "hide zeros" code `#,##0;-#,##0;;@`) renders "" for a
                    // zero. Never ship an empty display for a cell that really
                    // holds a value: the grid would paint a blank cell and the
                    // user reports "the numbers did not appear".
                    let plain = typed.display();
                    c.value = Some(if formatted.trim().is_empty() && !plain.is_empty() {
                        plain
                    } else {
                        formatted
                    });
                }
                cells.insert(key, c);
            }
        }
    }

    let bounds = range_bounds::used_bounds(&session, req.worksheet_index, &sheet);

    Ok(Json(RangeResponse {
        cells,
        total_rows: bounds.total_rows,
        total_cols: bounds.total_cols,
        range_start: format!("{},{}", req.start_row, req.start_col),
        range_end: format!("{},{}", req.end_row, req.end_col),
    }))
}

pub async fn handle_worksheet_meta(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<RangeRequest>,
) -> Result<Json<WorksheetMetaResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": e })),
            )
        })?;

    let sheet = session.sheet.read().await;

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid worksheet index" })),
        ));
    }

    let worksheet = &sheet.worksheets[req.worksheet_index];
    let bounds = range_bounds::used_bounds(&session, req.worksheet_index, &sheet);

    Ok(Json(WorksheetMetaResponse {
        total_rows: bounds.total_rows,
        total_cols: bounds.total_cols,
        name: worksheet.name.clone(),
        frozen_rows: worksheet.frozen_rows.unwrap_or(0),
        frozen_cols: worksheet.frozen_cols.unwrap_or(0),
    }))
}
