//! `GET /api/sheet/save-status` — the write-back state of a workbook (#3272).
//!
//! After a save whose file write failed or is waiting for its retry, the editor
//! polls this endpoint instead of guessing: it reports the typed state, the
//! failure code, the attempts spent and, when one is scheduled, the retry delay.
//! The call also reconciles a marker left by a previous process (the model is
//! reloaded from Drive and the owed write attempted once).

use crate::auth::{resolve_user_id, SheetUser};
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::state::{load_persisted_sheet_by_id, resolve_sheet_id, SaveBackState, SheetState};
use botsheet_core::types::LoadQuery;
use std::sync::Arc;

pub async fn handle_save_status(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Query(query): Query<LoadQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = query.id.as_deref().unwrap_or("").trim().to_string();
    if requested.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Sheet ID is required",
                "code": "sheet_id_required",
            })),
        ));
    }
    let sheet_id = resolve_sheet_id(&state, &user_id, &requested).await;
    if sheet_id.is_empty() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": botsheet_core::state::SHEET_NOT_FOUND,
                "code": "sheet_not_found",
            })),
        ));
    }

    // Load the persisted workbook first: a shared workbook lives under its
    // owner's namespace, so the write-back marker must be looked up for that
    // owner rather than the caller. A denied read never probes the marker.
    let (calculation, status_owner) =
        match load_persisted_sheet_by_id(&state, &user_id, &sheet_id).await {
            Ok(sheet) => (
                super::save_update::calculation_json(&sheet.worksheets),
                Some(sheet.owner_id),
            ),
            Err(error) => {
                log::debug!(
                    "sheet save-status: calculation source unavailable for {sheet_id}: {error}"
                );
                let denied = error.to_ascii_lowercase().contains("access denied");
                (
                    super::save_update::calculation_not_checked(&error),
                    if denied { None } else { Some(user_id) },
                )
            }
        };
    let write_back = match (state.on_save.as_ref(), status_owner) {
        (Some(hook), Some(owner)) => hook.status(&owner, &sheet_id).await,
        _ => SaveBackState::NoTarget,
    };
    let source_update = super::save_update::source_update_json(&write_back);
    Ok(Json(serde_json::json!({
        "id": sheet_id,
        "pending": write_back.is_pending(),
        "code": write_back.response_code(),
        "write_back": write_back,
        "source_update": source_update,
        "calculation": calculation,
    })))
}

#[cfg(test)]
#[path = "save_status_tests.rs"]
mod tests;
