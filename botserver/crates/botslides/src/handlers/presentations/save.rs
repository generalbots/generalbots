//! `POST /api/slides/save` and the rename route that delegates to it (#3270).
//!
//! Split out of `presentations.rs` to keep that module inside the project size
//! limit. The save reports the Drive object it wrote and the fidelity it
//! achieved, so the suite can never show a silent degradation.

use crate::auth::SlidesUser;
use crate::storage::{create_new_presentation, load_presentation_by_id, save_presentation_to_drive, DriveOps};
use crate::types::{
    PptxPatchReport, PresentationSaveResponse, SavePresentationRequest, SaveTargetInfo,
};
use crate::SlidesState;
use axum::{
    extract::State,
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::sync::Arc;
use uuid::Uuid;

/// `dir/sample.pptx` → `dir/sample.gbslides.pptx`; a path without an extension
/// gets `.gbslides.pptx` appended. Save-back never overwrites the source.
fn sibling_pptx_path(path: &str) -> String {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
    format!("{dir}{stem}.gbslides.pptx")
}

/// `POST /api/slides/rename` — the title editor and the AI fill both post
/// `{presentation_id, title}` here. It is the save path with only the name
/// changed, so the same owner/editor gate and the same persistence apply.
#[derive(Debug, serde::Deserialize)]
pub struct RenamePresentationRequest {
    pub presentation_id: String,
    pub title: String,
}

pub async fn handle_rename_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<RenamePresentationRequest>,
) -> Result<Json<PresentationSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    if req.presentation_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "presentation_id is required" })),
        ));
    }
    handle_save_presentation(
        State(state),
        user,
        Json(SavePresentationRequest {
            id: Some(req.presentation_id),
            name: Some(req.title),
            slides: None,
            theme: None,
        }),
    )
    .await
}

pub async fn handle_save_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<SavePresentationRequest>,
) -> Result<Json<PresentationSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    if req.id.as_deref() == Some("current") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                serde_json::json!({ "error": "Presentation id 'current' is not allowed; create a deck with a unique id first" }),
            ),
        ));
    }
    let presentation_id = req
        .id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    // Only the owner and an editor grant may write; a viewer/commenter save is
    // refused with a typed code instead of being persisted (#3059).
    let scope = crate::access::resolve_deck_scope(&state, &presentation_id, &user);
    if !scope.can_write() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let storage_owner = scope.storage_owner;

    // Always start from the stored deck when it exists: that preserves the
    // import source identity (needed for save-back to the .pptx) and the
    // creation timestamp even when the client posts a full slides+theme
    // payload (#1710).
    let mut presentation = match state.drive.as_ref() {
        Some(drive) => load_presentation_by_id(drive, &storage_owner, &presentation_id)
            .await
            .ok(),
        None => None,
    }
    .unwrap_or_else(|| {
        let mut fresh = create_new_presentation(&storage_owner);
        fresh.id = presentation_id.clone();
        fresh
    });
    if let Some(name) = req.name {
        presentation.name = name;
    }
    if let Some(slides) = req.slides {
        presentation.slides = slides;
    }
    if let Some(theme) = req.theme {
        presentation.theme = theme;
    }
    presentation.updated_at = Utc::now();

    // #3270 — the outcome of the Drive write-back, reported in the response
    // instead of a server log only. `write_back` holds the object that was
    // written plus its fidelity; `write_failure` holds why it could not be.
    let mut write_back: Option<(SaveTargetInfo, &'static str, Option<&'static str>)> = None;
    let mut write_failure: Option<(&'static str, String)> = None;
    // #3268 — what the PPTX patch preserved, re-emitted or refused.
    let mut patch: Option<PptxPatchReport> = None;

    if let Some(drive) = &state.drive {
        if let Err(e) = save_presentation_to_drive(drive, &storage_owner, &presentation).await {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::presentations", None)}),
                ),
            ));
        }
        // Save-back: a deck imported from a Drive .pptx writes the exported
        // presentation next to the source as `{stem}.gbslides.pptx` — the same
        // parity the sheet app gives (a `.gbsheet.xlsx` sibling). The original
        // object is never overwritten: the exporter models text, shapes,
        // images and notes, not every source feature (tables), so replacing
        // the upload could silently drop content (#1710). A failure here never
        // discards the deck JSON saved above.
        //
        // The source bucket arrived in the import request, so it is not
        // trusted for a write: only the bot's own Drive bucket is accepted,
        // which blocks cross-tenant writes from a crafted import.
        // The slides state's get_default_bot returns the bot NAME together
        // with the id; the id can be the nil fallback. Resolve the drive
        // location by name so an org-hosted default bot maps to {org}.gborg
        // (resolving the nil id used to yield `.gbai` and skip every
        // save-back) (#1710).
        let bot_bucket = state.conn.get().ok().map(|mut conn| {
            let (_bot_id, bot_name) = (state.get_default_bot)(&mut conn);
            botbasic_core::utils::bot_drive_location_for_name(&mut conn, &bot_name).bucket
        });
        if let (Some(bucket), Some(path)) = (
            presentation.source_bucket.as_deref(),
            presentation.source_path.as_deref(),
        ) {
            if bot_bucket.as_deref() != Some(bucket) {
                log::warn!(
                    "slides save-back skipped: source bucket '{bucket}' is not the bot drive bucket"
                );
                write_failure = Some((
                    "bucket_not_writable",
                    "the source bucket is not the bot drive bucket".to_string(),
                ));
            } else {
                // #2041/#3268 — save-back keeps the original package for the
                // edits the patch can express (text, paragraph add/remove,
                // moved text box, table cell) and refuses the rest instead of
                // re-authoring the deck behind the user's back.
                match crate::pptx::export_presentation_pptx(drive, &storage_owner, &presentation)
                    .await
                {
                    Ok(exported) => {
                        let fidelity = exported.fidelity;
                        let reason = exported.reason;
                        let warning_codes = exported.patch.warning_codes();
                        patch = Some(exported.patch);
                        if exported.refused {
                            // A refused patch never writes a package: the
                            // source stays untouched and the response names
                            // every edit it could not represent.
                            log::warn!(
                                "slides save-back refused for {bucket}/{path} ({warning_codes}); the source package is untouched"
                            );
                            write_failure = Some((
                                "patch_refused",
                                format!(
                                    "the original package cannot hold this edit ({warning_codes})"
                                ),
                            ));
                        } else {
                            log::info!(
                                "slides save-back {bucket}/{path}: {fidelity} package (reason: {})",
                                reason.unwrap_or("none")
                            );
                            let sibling = sibling_pptx_path(path);
                            let target = SaveTargetInfo {
                                bucket: bucket.to_string(),
                                path: sibling.clone(),
                                // The original object is never replaced: the
                                // exported package always lands on the sibling.
                                in_place: false,
                            };
                            // GHSA-7g4m-qrx4-c49j — the save-back rewrites
                            // this key on every save, so its public links go
                            // first.
                            match crate::storage::write_source_sibling(
                                drive,
                                &state.conn,
                                bucket,
                                &sibling,
                                exported.bytes,
                            )
                            .await
                            {
                                Ok(()) => write_back = Some((target, fidelity, reason)),
                                Err(e) => {
                                    log::warn!("slides save-back skipped: {e}");
                                    write_failure = Some(("write_failed", e));
                                }
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!("slides save-back export failed for {bucket}/{path}: {e}");
                        write_failure = Some(("export_failed", e));
                    }
                }
            }
        }
    }

    // Make the deck shareable from a fresh save: the collab dialog grants
    // roles on top of an existing owner row.
    crate::access::ensure_deck_owner(&state, &presentation_id, &user);

    let response = match (write_back, write_failure) {
        (Some((target, fidelity, reason)), _) => {
            let path = target.path.clone();
            PresentationSaveResponse::wrote_target(
                presentation_id,
                target,
                fidelity,
                reason,
                format!("Saved to {path} (the opened file was left untouched)"),
            )
        }
        (None, Some((reason, detail))) => {
            log::warn!("slides save-back failed: {reason}: {detail}");
            PresentationSaveResponse::write_failed(
                presentation_id,
                reason,
                format!(
                    "Presentation saved, but the Drive copy was not updated ({reason})"
                ),
            )
        }
        (None, None) => PresentationSaveResponse::model_only(
            presentation_id,
            Some("Presentation saved successfully".to_string()),
        ),
    };
    // #3268 — the counters and the typed warnings travel with the save, not
    // only in a server log.
    match patch {
        Some(patch) => Ok(Json(response.with_patch(patch))),
        None => Ok(Json(response)),
    }
}

#[cfg(test)]
mod tests {
    use super::sibling_pptx_path;

    #[test]
    fn save_back_uses_a_sibling_path() {
        assert_eq!(
            sibling_pptx_path("destacados/review.pptx"),
            "destacados/review.gbslides.pptx"
        );
        assert_eq!(sibling_pptx_path("review.pptx"), "review.gbslides.pptx");
        assert_eq!(
            sibling_pptx_path("folder/noext"),
            "folder/noext.gbslides.pptx"
        );
        assert_eq!(
            sibling_pptx_path("folder/two.dots.pptx"),
            "folder/two.dots.gbslides.pptx"
        );
    }
}
