//! Persisted terminal session/command history for the terminal UI.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use serde::Deserialize;

use crate::security::auth_api::types::AuthenticatedUser;

use super::audit_store;
use super::TerminalRouterState;

#[derive(Debug, Deserialize)]
pub(super) struct HistoryQuery {
    #[serde(default)]
    limit: Option<i64>,
    #[serde(default)]
    session_id: Option<String>,
}

pub(super) async fn terminal_history(
    State(state): State<Arc<TerminalRouterState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<HistoryQuery>,
) -> (StatusCode, Json<serde_json::Value>) {
    let limit = query.limit.unwrap_or(50).clamp(1, 200);
    let entries = match audit_store::list_entries(
        &state.pool,
        user.user_id,
        query.session_id.as_deref(),
        limit,
    ) {
        Ok(entries) => entries,
        Err(error) => {
            botlog::safe_warn!("terminal history list failed: {error}");
            return history_unavailable();
        }
    };
    let sessions = match audit_store::list_saved_sessions(&state.pool, user.user_id, 20) {
        Ok(sessions) => sessions,
        Err(error) => {
            botlog::safe_warn!("terminal history sessions failed: {error}");
            return history_unavailable();
        }
    };
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "entries": entries,
            "sessions": sessions,
        })),
    )
}

pub(super) async fn read_audit_entry(
    State(state): State<Arc<TerminalRouterState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(id): Path<String>,
) -> (StatusCode, Json<serde_json::Value>) {
    match audit_store::read_entry(&state.pool, user.user_id, &id) {
        Ok(Some(entry)) => (StatusCode::OK, Json(serde_json::json!(entry))),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "terminal_audit_not_found",
                "message": "Terminal history entry was not found.",
            })),
        ),
        Err(error) => {
            botlog::safe_warn!("terminal audit read failed: {error}");
            history_unavailable()
        }
    }
}

fn history_unavailable() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({
            "error": "terminal_history_unavailable",
            "message": "Terminal history is temporarily unavailable. Try again.",
        })),
    )
}
