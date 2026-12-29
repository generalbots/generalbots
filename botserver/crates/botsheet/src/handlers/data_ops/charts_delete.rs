//! Chart delete mutation (#4204 keeps the create/update module under the file
//! size ceiling).

use super::charts_persist::{load_chart_session, persist_chart_mutation, HandlerError};
use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::types::{DeleteChartRequest, SaveResponse};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::sync::Arc;

pub async fn handle_delete_chart(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<DeleteChartRequest>,
) -> Result<Json<SaveResponse>, HandlerError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let (session, resolved_sheet_id) =
        load_chart_session(&state, &user_id, &req.sheet_id).await?;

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

    let original = sheet.clone();
    let worksheet = &mut sheet.worksheets[req.worksheet_index];
    let mut found = false;
    if let Some(ref mut charts) = worksheet.charts {
        let before = charts.len();
        charts.retain(|chart| chart.id != req.chart_id);
        found = charts.len() != before;
    }
    if !found {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Chart not found" })),
        ));
    }

    sheet.updated_at = Utc::now();
    let snapshot = sheet.clone();
    drop(sheet);
    persist_chart_mutation(&state, &user_id, &session, original, snapshot).await?;
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "sheet_mutation",
        serde_json::json!({ "sheet_id": resolved_sheet_id }),
    );

    Ok(Json(SaveResponse {
        id: resolved_sheet_id,
        success: true,
        message: Some("Chart deleted".to_string()),
    }))
}
