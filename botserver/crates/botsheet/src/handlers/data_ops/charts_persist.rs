//! Session resolution and persistence shared by chart mutations (#4211/#4214).

use crate::auth::SheetUser;
use crate::state::SheetState;
use crate::types::Spreadsheet;
use axum::http::StatusCode;
use axum::Json;
use botsheet_core::sessions::SheetSession;
use std::sync::Arc;

pub(super) type HandlerError = (StatusCode, Json<serde_json::Value>);

/// Resolves the live workbook id (including the modal's `current` placeholder)
/// and maps access/session failures to explicit statuses instead of a blanket
/// 404. A missing or stale id is named as such in the response.
pub(super) async fn load_chart_session(
    state: &Arc<SheetState>,
    user_id: &str,
    requested_id: &str,
) -> Result<(Arc<SheetSession>, String), HandlerError> {
    let sheet_id = {
        let trimmed = requested_id.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("current")
            || trimmed.eq_ignore_ascii_case("loading")
        {
            botsheet_core::state::resolve_sheet_id(state, user_id, "current").await
        } else {
            trimmed.to_string()
        }
    };
    if sheet_id.trim().is_empty() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Sheet not found" })),
        ));
    }
    match state.sessions.get_or_load(state, user_id, &sheet_id).await {
        Ok(session) => Ok((session, sheet_id)),
        Err(error) if error.to_ascii_lowercase().contains("access denied") => Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": "Access denied" })),
        )),
        Err(error) => Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": error })),
        )),
    }
}

pub(super) async fn persist_chart_mutation(
    state: &Arc<SheetState>,
    user_id: &str,
    session: &Arc<SheetSession>,
    original: Spreadsheet,
    snapshot: Spreadsheet,
) -> Result<(), HandlerError> {
    match crate::state::save_sheet_to_drive(state, user_id, &snapshot).await {
        Ok(outcome) => {
            crate::handlers::save_report::log_write_back(&snapshot.id, &outcome);
            Ok(())
        }
        Err(error) => {
            let mut guard = session.sheet.write().await;
            *guard = original;
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Chart could not be persisted: {error}"),
                    "code": "chart_save_failed",
                })),
            ))
        }
    }
}
