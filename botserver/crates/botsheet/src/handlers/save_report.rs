//! Save response shape for the write-back outcome (#3272).
//!
//! The workbook JSON is persisted before the file write is attempted, so a
//! write-back failure never loses the edits. It must, however, never be
//! reported as a clean save either: this module turns the typed
//! [`SheetSaveOutcome`] into the body the editor reads.
//!
//! A completed write (or a workbook that was never opened from Drive) answers
//! `200` with `write_back.state = "ok"` / `"no_target"`. A write that failed or
//! is waiting for its retry answers `502` with a machine `code`
//! (`sheet_write_back_pending` / `sheet_write_back_failed`), the retry state and
//! an `error` sentence, so the existing editor shows a failure notice instead of
//! "saved".

use axum::{http::StatusCode, Json};
use botsheet_core::types::SheetSaveOutcome;

use super::save_update::source_update_json;

pub type SaveReply = Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)>;

/// A plain success reply for actions that do not write a file (rename, …).
pub fn saved(id: &str, message: &str) -> SaveReply {
    Ok(Json(serde_json::json!({
        "id": id,
        "success": true,
        "message": message,
        "write_back": botsheet_core::state::SaveBackState::NoTarget,
    })))
}

/// A plain success reply that also names the workbook's sheet count (#4156), so
/// the editor's My Sheets card matches the server instead of falling back to 0.
pub fn saved_count(id: &str, message: &str, worksheet_count: usize) -> SaveReply {
    Ok(Json(serde_json::json!({
        "id": id,
        "success": true,
        "message": message,
        "worksheet_count": worksheet_count,
        "write_back": botsheet_core::state::SaveBackState::NoTarget,
    })))
}

/// The reply for a save that persisted the model and attempted the file write.
pub fn save_reply(
    id: &str,
    message: String,
    outcome: &SheetSaveOutcome,
    worksheet_count: usize,
    calculation: serde_json::Value,
) -> SaveReply {
    let write_back = &outcome.write_back;
    let mut body = serde_json::json!({
        "id": id,
        "success": write_back.is_ok(),
        // The working copy is durable even when the file write is not.
        "model_saved": true,
        // #4156 — the saved workbook's authoritative worksheet set. The editor
        // paints the My Sheets card from this instead of guessing.
        "worksheet_count": worksheet_count,
        "write_back": write_back,
        "source_update": source_update_json(write_back),
        "calculation": calculation,
    });
    match write_back.response_code() {
        None => {
            body["message"] = serde_json::Value::String(message);
            Ok(Json(body))
        }
        Some(code) => {
            // The editor keys off the HTTP status: only a write-back that
            // completed may look like a save of the opened file.
            log::warn!(
                "sheet {id}: save answered {code} ({}, attempts {})",
                write_back
                    .code()
                    .map_or("unknown", botsheet_core::state::SaveBackCode::as_str),
                write_back.attempts()
            );
            body["code"] = serde_json::Value::String(code.to_string());
            body["error"] = serde_json::Value::String(message.clone());
            body["message"] = serde_json::Value::String(message);
            Err((StatusCode::BAD_GATEWAY, Json(body)))
        }
    }
}

/// Logs a write-back that did not complete for the secondary save paths
/// (pivot, cash flow, import), which answer with their own payload. Their save
/// is still visible through the status endpoint.
pub fn log_write_back(sheet_id: &str, outcome: &SheetSaveOutcome) {
    let write_back = &outcome.write_back;
    if let Some(code) = write_back.response_code() {
        log::warn!(
            "sheet {sheet_id}: {code} ({}, attempts {})",
            write_back
                .code()
                .map_or("unknown", botsheet_core::state::SaveBackCode::as_str),
            write_back.attempts()
        );
    }
}
