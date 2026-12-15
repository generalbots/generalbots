//! `POST /api/slides/save` and the rename route that delegates to it (#3270).
//!
//! Split out of `presentations.rs` to keep that module inside the project size
//! limit. The save reports the Drive object it wrote and the fidelity it
//! achieved, so the suite can never show a silent degradation.

use crate::auth::SlidesUser;
use crate::storage::{
    create_new_presentation, get_user_presentations_path, load_presentation_by_id,
    save_presentation_to_drive, DriveOps, PRESENTATION_NOT_FOUND,
};
use crate::types::{
    PptxPatchReport, Presentation, PresentationSaveResponse, SavePresentationRequest, SaveTargetInfo,
};
use crate::SlidesState;
use axum::{extract::State, http::StatusCode, Json};
use chrono::Utc;
use std::sync::Arc;
use uuid::Uuid;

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
    handle_save_presentation_with_policy(
        State(state),
        user,
        Json(SavePresentationRequest {
            id: Some(req.presentation_id),
            name: Some(req.title),
            slides: None,
            theme: None,
        }),
        false,
    )
    .await
}

/// Loads the deck a save must update.
///
/// #3734 — only a real "not found" may become a fresh deck. A read or parse
/// failure must propagate: the old `.ok()` + `unwrap_or_else` turned a
/// transient failure into a blank deck and then saved it over the edited one
/// (a rename rewrites the stored JSON).
async fn load_stored_for_save<D: DriveOps>(
    drive: &D,
    owner_id: &str,
    presentation_id: &str,
) -> Result<Option<Presentation>, String> {
    match load_presentation_by_id(drive, owner_id, presentation_id).await {
        Ok(presentation) => Ok(Some(presentation)),
        Err(error) if error == PRESENTATION_NOT_FOUND => Ok(None),
        Err(error) => Err(error),
    }
}

pub async fn handle_save_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<SavePresentationRequest>,
) -> Result<Json<PresentationSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    handle_save_presentation_with_policy(State(state), user, Json(req), true).await
}

/// `allow_create` is false for a rename: a rename always requires the existing
/// deck, so a missing/absent read can never resurrect a blank deck under the
/// id the edited deck used (#3734).
async fn handle_save_presentation_with_policy<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<SavePresentationRequest>,
    allow_create: bool,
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
    let scope = crate::access::resolve_deck_scope_with_own(&state, &presentation_id, &user).await;
    if !scope.can_write() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let storage_owner = scope.storage_owner;

    // #4140 — a save must never be acknowledged when the deck cannot be made
    // durable. Without Drive there is no object to write, so answer "not
    // saved" (retryable) instead of the old model-only success receipt.
    let Some(drive) = state.drive.as_ref() else {
        log::warn!(
            "slides save: refusing to acknowledge {presentation_id}: Drive persistence is unavailable"
        );
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "The presentation was not saved; storage is unavailable — try again.",
                "code": "slides_save_unavailable",
                "retryable": true
            })),
        ));
    };

    // Always start from the stored deck when it exists: that preserves the
    // import source identity (needed for save-back to the .pptx) and the
    // creation timestamp even when the client posts a full slides+theme
    // payload (#1710).
    let mut presentation = match load_stored_for_save(drive, &storage_owner, &presentation_id).await {
        Ok(Some(presentation)) => presentation,
        Ok(None) if allow_create => {
            let mut fresh = create_new_presentation(&storage_owner);
            fresh.id = presentation_id.clone();
            fresh
        }
        Ok(None) => {
            // #3734 — a rename never creates. Without this, a deck deleted (or
            // hidden by a failed lookup) between the open and the rename would
            // be resurrected as a fresh blank deck under the same id.
            log::warn!(
                "slides save: refusing to rename missing deck {presentation_id}: nothing to update"
            );
            return Err(super::deck_read_failure(PRESENTATION_NOT_FOUND.to_string()));
        }
        Err(error) => {
            // #3734 — never fabricate a blank deck for a failed read. The
            // caller keeps the edited deck and retries; nothing is written.
            log::warn!(
                "slides save: refusing to replace deck {presentation_id}: read failed: {error}"
            );
            return Err(super::deck_read_failure(error));
        }
    };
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
    // #4140 — the deck's own Drive object, written below. A new/edited deck
    // always has this identity even when it has no Office package to write back.
    let mut model_identity: Option<SaveTargetInfo> = None;

    if let Err(e) = save_presentation_to_drive(drive, &storage_owner, &presentation).await {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::presentations", None)}),
            ),
        ));
    }
    model_identity = Some(SaveTargetInfo {
        bucket: "gbo".to_string(),
        path: format!(
            "{}/{}.json",
            get_user_presentations_path(&storage_owner),
            presentation_id
        ),
        // The deck model is the durable object itself, not a copy of an
        // opened file: the identity above is what the client must show.
        in_place: true,
    });
    // Save-back (#1710, #3268): a deck imported from a Drive .pptx writes
    // the package back to the object the user opened **when the patch can
    // express every edit** (in place), and to the `{stem}.gbslides.pptx`
    // sibling when the deck had to be rebuilt — a regeneration never
    // replaces the upload, because it would silently drop what the model
    // cannot express. A failure here never discards the deck JSON saved
    // above.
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
        // #3268 — the destination is re-authorised on every save: a
        // preserved package goes back to the opened object (in place), a
        // rebuilt one to the sibling, and a bucket/path the caller may not
        // write is refused with a typed code instead of being trusted
        // because it was recorded at import time.
        match crate::pptx::export_presentation_pptx(drive, &storage_owner, &presentation).await
        {
            Ok(exported) => {
                let fidelity = exported.fidelity;
                let reason = exported.reason;
                let warning_codes = exported.patch.warning_codes();
                patch = Some(exported.patch);
                if exported.refused {
                    // A refused patch never writes a package: the source
                    // stays untouched and the response names every edit it
                    // could not represent.
                    log::warn!(
                        "slides save-back refused for {bucket}/{path} ({warning_codes}); the source package is untouched"
                    );
                    write_failure = Some((
                        "patch_refused",
                        format!("the original package cannot hold this edit ({warning_codes})"),
                    ));
                } else {
                    let destination = super::save_target::destination(
                        bucket,
                        path,
                        &storage_owner,
                        bot_bucket.as_deref(),
                        exported.in_place,
                    );
                    match destination {
                        Ok(destination) => {
                            log::info!(
                                "slides save-back {bucket}/{}: {fidelity} package, in place: {} (reason: {})",
                                destination.key,
                                destination.in_place,
                                reason.unwrap_or("none")
                            );
                            let target = SaveTargetInfo {
                                bucket: bucket.to_string(),
                                path: destination.key.clone(),
                                in_place: destination.in_place,
                            };
                            // GHSA-7g4m-qrx4-c49j — the save-back rewrites
                            // this key on every save, so its public links go
                            // first. A failed revocation writes nothing.
                            let revoke = |bucket: &str, key: &str| {
                                botdrive::drive_handlers::revoke_links_for_pool(
                                    &state.conn,
                                    bucket,
                                    key,
                                )
                            };
                            match crate::storage::write_source_object(
                                drive,
                                bucket,
                                &destination.key,
                                exported.bytes,
                                revoke,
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
                        Err(code) => {
                            log::warn!(
                                "slides save-back refused {bucket}/{path} for {storage_owner}: {code}"
                            );
                            write_failure = Some((
                                code,
                                "the opened object cannot be re-authorised for this save"
                                    .to_string(),
                            ));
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

    // Make the deck shareable from a fresh save: the collab dialog grants
    // roles on top of an existing owner row.
    crate::access::ensure_deck_owner(&state, &presentation_id, &user);

    let response = match (write_back, write_failure) {
        (Some((target, fidelity, reason)), _) => {
            let path = target.path.clone();
            let in_place = target.in_place;
            PresentationSaveResponse::wrote_target(
                presentation_id,
                target,
                fidelity,
                reason,
                if in_place {
                    format!("Saved to {path}")
                } else {
                    format!("Saved to {path} (the opened file was left untouched)")
                },
            )
        }
        (None, Some((reason, detail))) => {
            log::warn!("slides save-back failed: {reason}: {detail}");
            PresentationSaveResponse::write_failed(
                presentation_id,
                reason,
                format!("Presentation saved, but the Drive copy was not updated ({reason})"),
            )
        }
        (None, None) => {
            let Some(target) = model_identity else {
                // Defensive: a save that wrote nothing must never be reported
                // as success (#4140). This arm is unreachable while the Drive
                // check above is in place.
                return Err((
                    StatusCode::SERVICE_UNAVAILABLE,
                    Json(serde_json::json!({
                        "error": "The presentation was not saved; no durable object was written — try again.",
                        "code": "slides_save_unavailable",
                        "retryable": true
                    })),
                ));
            };
            let path = target.path.clone();
            PresentationSaveResponse::model_saved(
                presentation_id,
                target,
                format!("Saved to {path}"),
            )
        }
    };
    // #3268 — the counters and the typed warnings travel with the save, not
    // only in a server log.
    match patch {
        Some(patch) => Ok(Json(response.with_patch(patch))),
        None => Ok(Json(response)),
    }
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod save_tests;
