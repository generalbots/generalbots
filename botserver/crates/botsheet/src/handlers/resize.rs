//! Row/column resize handler (#786), split from [`super::grid_ops`] so both
//! files stay small and the paste path can be read on its own.

use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::types::{ResizeRequest, SaveResponse};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

fn sheet_error(e: String) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::NOT_FOUND,
        Json(serde_json::json!({ "error": e })),
    )
}

fn bad_request(msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::BAD_REQUEST,
        Json(serde_json::json!({ "error": msg })),
    )
}

/// Sets a row height or column width on a worksheet (#786). Both may be sent
/// in one request; bounds are Excel's grid limits.
pub async fn handle_resize(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<ResizeRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(sheet_error)?;

    let mut sheet = session.sheet.write().await;
    if let Err(e) = botsheet_core::state::ensure_write_allowed(&user_id, &sheet) {
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": e })),
        ));
    }

    if req.worksheet_index >= sheet.worksheets.len() {
        return Err(bad_request("Invalid worksheet index"));
    }

    let worksheet = &mut sheet.worksheets[req.worksheet_index];

    if let (Some(row), Some(height)) = (req.row, req.height) {
        if row >= crate::handlers::cell_ops::MAX_ROWS {
            return Err(bad_request("Row out of grid bounds"));
        }
        let heights = worksheet.row_heights.get_or_insert_with(HashMap::new);
        if height == 0 {
            heights.remove(&row);
        } else {
            heights.insert(row, height);
        }
    }

    if let (Some(col), Some(width)) = (req.col, req.width) {
        if col >= crate::handlers::cell_ops::MAX_COLS {
            return Err(bad_request("Column out of grid bounds"));
        }
        let widths = worksheet.column_widths.get_or_insert_with(HashMap::new);
        if width == 0 {
            widths.remove(&col);
        } else {
            widths.insert(col, width);
        }
    }

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "resize",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "row": req.row,
            "col": req.col,
            "height": req.height,
            "width": req.width,
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Size updated".to_string()),
    }))
}
