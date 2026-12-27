use crate::auth::{resolve_user_id, SheetUser};
use crate::state::SheetState;
use crate::types::{SaveResponse, TableRequest};
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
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

pub use super::paste::handle_paste;

/// Creates a table over the given range (#790). Tables live in
/// `Worksheet.tables` and are persisted with the sheet; the id doubles as the
/// table's human-readable name for now.
pub async fn handle_table_create(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<TableRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let name = req
        .name
        .clone()
        .filter(|n| !n.trim().is_empty())
        .ok_or_else(|| bad_request("Table name is required"))?;

    if req.start_row > req.end_row || req.start_col > req.end_col {
        return Err(bad_request("Invalid table range"));
    }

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
    let tables = worksheet.tables.get_or_insert_with(Vec::new);
    if tables.iter().any(|t| t.id == name) {
        return Err(bad_request("Table with this name already exists"));
    }
    tables.push(crate::types::TableConfig {
        id: name.clone(),
        name,
        start_row: req.start_row,
        start_col: req.start_col,
        end_row: req.end_row,
        end_col: req.end_col,
        has_header_row: true,
        columns: None,
    });

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "table_create",
        serde_json::json!({
            "sheet_id": req.sheet_id,
            "worksheet_index": req.worksheet_index,
            "name": req.name,
            "range": format!("{}:{}", req.start_row, req.end_row),
        }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Table created".to_string()),
    }))
}

/// Lists all tables on a worksheet (#790).
pub async fn handle_table_list(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<TableRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;

    let session = state
        .sessions
        .get_or_load(&state, &user_id, &req.sheet_id)
        .await
        .map_err(sheet_error)?;

    let sheet = session.sheet.read().await;
    if req.worksheet_index >= sheet.worksheets.len() {
        return Err(bad_request("Invalid worksheet index"));
    }
    let worksheet = &sheet.worksheets[req.worksheet_index];
    let tables = worksheet.tables.as_deref().unwrap_or(&[]);
    Ok(Json(serde_json::json!({
        "tables": tables.iter().map(|t| {
            serde_json::json!({
                "id": t.id,
                "name": t.name,
                "start_row": t.start_row,
                "start_col": t.start_col,
                "end_row": t.end_row,
                "end_col": t.end_col,
                "has_header_row": t.has_header_row,
            })
        }).collect::<Vec<_>>(),
    })))
}

pub async fn handle_table_delete(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<TableRequest>,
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
    let Some(tables) = &mut worksheet.tables else {
        return Err(bad_request("Table not found"));
    };
    let before = tables.len();
    tables.retain(|t| t.id != req.name.as_deref().unwrap_or(""));
    if tables.len() == before {
        return Err(bad_request("Table not found"));
    }

    sheet.updated_at = Utc::now();
    state.sessions.record(
        &session,
        &state,
        &user_id,
        "table_delete",
        serde_json::json!({ "sheet_id": req.sheet_id, "table_id": req.name }),
    );

    Ok(Json(SaveResponse {
        id: req.sheet_id,
        success: true,
        message: Some("Table deleted".to_string()),
    }))
}
