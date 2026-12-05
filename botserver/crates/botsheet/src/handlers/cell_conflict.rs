//! Typed refusal for a write whose version cursor is behind the cell (#3208).
//!
//! The body carries everything the resolution affordance needs — the version
//! the client is missing, who wrote it and what that value was — so the edit is
//! surfaced instead of lost.

use crate::collaboration::StaleWrite;
use axum::{http::StatusCode, Json};

pub(crate) fn stale_write(
    conflict: &StaleWrite,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "success": false,
            "code": "sheet_write_stale",
            "error": "This cell changed after you last synced",
            "conflict": conflict,
        })),
    )
}
