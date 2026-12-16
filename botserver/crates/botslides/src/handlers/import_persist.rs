//! Persistence gate for accepted Slides imports (#2927, #3576).
//!
//! Both the new-deck path and the re-opened-Drive-source path go through
//! [`persist_import`] so a sanitized package can never be stored without its
//! metadata row (or vice versa) and a failed new import leaves nothing behind.

use crate::storage::{
    save_presentation_pptx, save_presentation_to_drive, DriveOps,
};
use crate::types::Presentation;
use axum::{http::StatusCode, Json};
use botsecurity_core::error_sanitizer::log_and_sanitize_json;

/// Storage failures are infrastructure errors: log the cause server-side and
/// answer with the shared sanitized envelope, never with the raw Drive error.
fn storage_rejection(error: &str, context: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(serde_json::json!({
            "error": log_and_sanitize_json(&error, context, None)
        })),
    )
}

/// The one persistence gate for every accepted import.
///
/// #2927 — the sanitized package used to be written to Drive without writing
/// the presentation metadata row on some paths (or with the failure only
/// logged), so `/api/slides/list` stayed empty and no notice reached the
/// caller. Both the new-deck path and the re-opened-Drive-source path now call
/// this function. #3576 — on a new deck the package is written first and the
/// metadata row second; if the row fails, the package is removed so a failed
/// import leaves nothing behind. A re-opened deck keeps its existing row.
pub(super) async fn persist_import<D: DriveOps>(
    drive: Option<&D>,
    user_id: &str,
    presentation: &Presentation,
    pptx_bytes: Option<&[u8]>,
    notices: Vec<crate::import_notice::SecurityNotice>,
    create: bool,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    if let Some(drive) = drive {
        if create {
            // #3734 — snapshot a pre-existing package before writing. Cleanup
            // after a failed metadata write may only remove an object this
            // import created; a package already on Drive is restored byte for
            // byte instead of being deleted. An unreadable package state is a
            // hard failure before anything is written, never "absent".
            let previous_package = if pptx_bytes.is_some() {
                let path = crate::storage::get_presentation_pptx_path(user_id, &presentation.id);
                match drive.get_object("gbo", &path).await {
                    Ok(existing) => Some((path, existing)),
                    Err(error) if error.contains("404") => None,
                    Err(error) => {
                        log::error!(
                            "botslides::import: cannot read package state for {path}: {error}"
                        );
                        return Err(storage_rejection(
                            &error,
                            "botslides::handlers::import::package",
                        ));
                    }
                }
            } else {
                None
            };
            if let Some(bytes) = pptx_bytes {
                save_presentation_pptx(drive, user_id, &presentation.id, bytes)
                    .await
                    .map_err(|error| {
                        log::error!("botslides::import: package save failed: {error}");
                        storage_rejection(&error, "botslides::handlers::import::package")
                    })?;
            }
            if let Err(error) = save_presentation_to_drive(drive, user_id, presentation).await {
                if let Some((path, existing)) = previous_package {
                    if let Err(restore) = drive
                        .put_object(
                            "gbo",
                            &path,
                            existing,
                            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                        )
                        .await
                    {
                        log::error!(
                            "botslides::import: could not restore previous package {path}: {restore}"
                        );
                    }
                } else if pptx_bytes.is_some() {
                    let path = crate::storage::get_presentation_pptx_path(user_id, &presentation.id);
                    if let Err(cleanup) = drive.delete_object("gbo", &path).await {
                        log::warn!("botslides::import: could not remove partial {path}: {cleanup}");
                    }
                }
                log::error!("botslides::import: metadata save failed: {error}");
                return Err(storage_rejection(
                    &error,
                    "botslides::handlers::import::metadata",
                ));
            }
        } else {
            save_presentation_to_drive(drive, user_id, presentation)
                .await
                .map_err(|error| {
                    log::error!("botslides::import: metadata save failed: {error}");
                    storage_rejection(&error, "botslides::handlers::import::metadata")
                })?;
            if let Some(bytes) = pptx_bytes {
                save_presentation_pptx(drive, user_id, &presentation.id, bytes)
                    .await
                    .map_err(|error| {
                        log::error!("botslides::import: package save failed: {error}");
                        storage_rejection(&error, "botslides::handlers::import::package")
                    })?;
            }
        }
    }
    crate::import_notice::with_notices(presentation, notices)
}
