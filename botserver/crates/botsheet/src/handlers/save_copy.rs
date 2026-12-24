//! `POST /api/sheet/save-copy` — write the read-only source's sibling copy (#4690).
//!
//! `source_update.copy_action` on a `write_denied` save-back names the exact
//! `.gbsheet.xlsx` sibling. The editor calls this endpoint with the sheet id
//! and (optionally) that destination. The server reloads the persisted model,
//! checks the caller may edit it, re-runs the tenant/owner gate and writes the
//! verified candidate only to that canonical sibling.

use crate::auth::{acl_allows_edit, resolve_user_id, resolve_user_name, SheetUser};
use crate::state::{load_sheet_by_id, resolve_sheet_id, SheetState};
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use std::sync::Arc;

/// Body of `POST /api/sheet/save-copy`.
#[derive(Debug, Clone, Deserialize)]
pub struct SaveCopyRequest {
    #[serde(default)]
    pub id: Option<String>,
    /// The destination named by `source_update.copy_action.destination`.
    #[serde(default)]
    pub destination: Option<String>,
}

pub type CopyReply = Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)>;

fn refusal(
    status: StatusCode,
    code: &str,
    message: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        status,
        Json(serde_json::json!({
            "error": message,
            "success": false,
            "code": code,
        })),
    )
}

fn retryable_refusal(
    code: &str,
    message: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({
            "error": message,
            "success": false,
            "code": code,
            "retryable": true,
        })),
    )
}

fn acl_denied() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "This share does not allow editing",
            "success": false,
            "code": "sheet_acl_denied",
            "reason": "insufficient-role",
        })),
    )
}

fn map_copy_error(
    error: crate::storage::save_copy::SaveCopyError,
) -> (StatusCode, Json<serde_json::Value>) {
    use crate::storage::save_copy::SaveCopyError;
    match error {
        SaveCopyError::NoSource => refusal(
            StatusCode::CONFLICT,
            "sheet_copy_no_source",
            "This workbook was not opened from a Drive file",
        ),
        SaveCopyError::NotOffered => refusal(
            StatusCode::CONFLICT,
            "sheet_copy_not_available",
            "Save a copy is only offered after the source refused a read-only write",
        ),
        SaveCopyError::DestinationMismatch { expected, .. } => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": format!("The copy destination must be {expected}"),
                "success": false,
                "code": "sheet_copy_destination_mismatch",
                "destination": expected,
            })),
        ),
        SaveCopyError::UnsafeDestination(_) => refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "sheet_copy_destination_unsafe",
            "The copy destination is not a safe sibling path",
        ),
        SaveCopyError::Forbidden(message) => {
            refusal(StatusCode::FORBIDDEN, "sheet_copy_forbidden", &message)
        }
        SaveCopyError::DestinationExists(destination) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": format!("The copy destination already exists: {destination}"),
                "success": false,
                "code": "sheet_copy_destination_exists",
                "destination": destination,
            })),
        ),
        SaveCopyError::StorageUnavailable(_) => retryable_refusal(
            "sheet_copy_storage_unavailable",
            "The copy destination could not be checked; retry",
        ),
        SaveCopyError::ProduceFailed(message) => {
            log::warn!("sheet save-copy: cannot produce candidate: {message}");
            refusal(
                StatusCode::UNPROCESSABLE_ENTITY,
                "sheet_copy_produce_failed",
                "The workbook copy could not be produced",
            )
        }
        SaveCopyError::InvalidCandidate => refusal(
            StatusCode::INTERNAL_SERVER_ERROR,
            "sheet_copy_candidate_invalid",
            "The produced copy was not a valid OOXML workbook",
        ),
        SaveCopyError::UploadFailed(_) => {
            retryable_refusal(
                "sheet_copy_upload_failed",
                "The copy could not be written; retry",
            )
        }
    }
}

pub async fn handle_save_copy(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(req): Json<SaveCopyRequest>,
) -> CopyReply {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = resolve_user_name(user.as_deref()).unwrap_or_default();
    let requested = req.id.as_deref().unwrap_or("").trim();
    if requested.is_empty() {
        return Err(refusal(
            StatusCode::BAD_REQUEST,
            "sheet_id_required",
            "Sheet ID is required",
        ));
    }
    let sheet_id = resolve_sheet_id(&state, &user_id, requested).await;
    if sheet_id.is_empty() || sheet_id == "current" {
        return Err(refusal(
            StatusCode::NOT_FOUND,
            "sheet_not_found",
            botsheet_core::state::SHEET_NOT_FOUND,
        ));
    }
    let sheet = match load_sheet_by_id(&state, &user_id, &sheet_id).await {
        Ok(sheet) => sheet,
        Err(error) => return Err(crate::handlers::sheet_load_error(error)),
    };
    if !crate::state::can_write_sheet(&user_id, &sheet)
        || !acl_allows_edit(&sheet.owner_id, &sheet.acl, &user_id, &user_name)
    {
        return Err(acl_denied());
    }
    let Some(hook) = state.on_save.as_ref() else {
        return Err(refusal(
            StatusCode::CONFLICT,
            "sheet_copy_not_available",
            "Save a copy is only offered after the source refused a read-only write",
        ));
    };
    let status = hook.status(&sheet.owner_id, &sheet.id).await;
    let Some(drive) = state.drive.as_ref() else {
        return Err(retryable_refusal(
            "sheet_copy_storage_unavailable",
            "Drive is not available for saving a copy",
        ));
    };
    let receipt = match crate::storage::save_copy::write_save_copy(
        drive,
        &sheet,
        &status,
        req.destination.as_deref(),
    )
    .await
    {
        Ok(receipt) => receipt,
        Err(error) => return Err(map_copy_error(error)),
    };
    Ok(Json(serde_json::json!({
        "id": receipt.id,
        "success": true,
        "model_saved": true,
        "message": format!("Saved a copy to {}", receipt.destination),
        "source_updated": false,
        "copy": {
            "action": "save_copy",
            "bucket": receipt.bucket,
            "source_path": receipt.source_path,
            "destination": receipt.destination,
            "bytes": receipt.bytes,
            "reason": "source_read_only",
        },
        "source_update": crate::handlers::save_update::source_update_json(&status),
        "calculation": crate::handlers::save_update::calculation_json(&sheet.worksheets),
    })))
}

#[cfg(all(test, feature = "xlsx"))]
#[path = "save_copy_tests.rs"]
mod tests;
