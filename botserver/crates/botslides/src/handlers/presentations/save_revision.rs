//! #3716 — conditional deck JSON persistence for the save route.
//!
//! The deck read records the storage validator; the write carries it as
//! `If-Match` (or `If-None-Match: *` for a new id). A concurrent replica saving
//! from the same base loses the conditional write and gets `409 stale_revision`
//! instead of silently replacing the newer deck.

use crate::storage::{
    load_presentation_by_id, save_presentation_to_drive, save_presentation_to_drive_conditional,
    DeckSaveError, DriveOps,
};
use crate::types::{presentation_revision, Presentation, SourceVersion};
use axum::http::StatusCode;
use axum::Json;

pub(super) async fn persist_deck<D: DriveOps>(
    drive: &D,
    storage_owner: &str,
    presentation_id: &str,
    presentation: &Presentation,
    conditional_write: bool,
    loaded_version: Option<&SourceVersion>,
    client_revision: Option<u64>,
    loaded_revision: Option<u64>,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let deck_save = if conditional_write {
        save_presentation_to_drive_conditional(
            drive,
            storage_owner,
            presentation,
            loaded_version,
        )
        .await
    } else {
        save_presentation_to_drive(drive, storage_owner, presentation)
            .await
            .map_err(DeckSaveError::Failed)
    };
    match deck_save {
        Ok(()) => Ok(()),
        Err(DeckSaveError::Conflict { .. }) => {
            log::warn!(
                "slides save: stored deck changed before write for {presentation_id}; refusing stale save"
            );
            let current_revision =
                match load_presentation_by_id(drive, storage_owner, presentation_id).await {
                    Ok(current) => presentation_revision(&current),
                    Err(_) => loaded_revision.unwrap_or(0),
                };
            let expected = client_revision
                .or(loaded_revision)
                .unwrap_or(current_revision);
            Err(crate::handlers::presentations::save_target::stale_revision_rejection(
                expected,
                current_revision,
            ))
        }
        Err(DeckSaveError::Failed(e)) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::presentations", None)}),
            ),
        )),
    }
}
