//! `POST /api/slides/save` and the rename route (#3270), reporting the Drive
//! object written and the fidelity achieved so no silent degradation occurs.

use crate::auth::SlidesUser;
use crate::storage::{
    create_new_presentation, get_user_presentations_path, load_presentation_for_save,
    load_presentation_pptx_checked, load_source_binding, save_source_binding,
    storage_failure_kind, DeckLoad, DriveOps, StorageFailureKind, PRESENTATION_NOT_FOUND,
};
use crate::types::{
    presentation_revision, PptxPatchReport, PresentationSaveResponse,
    SavePresentationRequest, SaveTargetInfo, SourceBinding, SourceConflict,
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
            revision: None,
            new_blank: None,
            diagram_updates: None,
            sections: None,
        }),
        false,
    )
    .await
}

/// Loads the deck a save must update (#3734): the versioned read also carries
/// the storage validator the conditional deck write requires (#3716).
async fn load_stored_for_save<D: DriveOps>(
    drive: &D,
    owner_id: &str,
    presentation_id: &str,
) -> Result<DeckLoad, String> {
    load_presentation_for_save(drive, owner_id, presentation_id).await
}

pub async fn handle_save_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<SavePresentationRequest>,
) -> Result<Json<PresentationSaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    handle_save_presentation_with_policy(State(state), user, Json(req), true).await
}

/// `allow_create` is false for a rename: a missing read never resurrects a
/// blank deck under the id the edited deck used (#3734).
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
    let client_revision = req.revision;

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

    // #3734 — never fabricate a blank deck for a failed read. The caller keeps
    // the edited deck and retries; nothing is written.
    let mut loaded_revision: Option<u64> = None;
    let loaded = match load_stored_for_save(drive, &storage_owner, &presentation_id).await {
        Ok(loaded) => loaded,
        Err(error) => {
            log::warn!(
                "slides save: refusing to replace deck {presentation_id}: read failed: {error}"
            );
            return Err(super::save_target::save_read_rejection(error));
        }
    };
    let DeckLoad {
        presentation: loaded_presentation,
        version: loaded_version,
        conditional_write,
    } = loaded;
    let mut presentation = match loaded_presentation {
        Some(presentation) => {
            loaded_revision = Some(presentation_revision(&presentation));
            presentation
        }
        None if allow_create => {
            let mut fresh = create_new_presentation(&storage_owner);
            fresh.id = presentation_id.clone();
            fresh
        }
        None => {
            // #3734 — a rename never creates. Without this, a deck deleted (or
            // hidden by a failed lookup) between the open and the rename would
            // be resurrected as a fresh blank deck under the same id.
            log::warn!(
                "slides save: refusing to rename missing deck {presentation_id}: nothing to update"
            );
            return Err(super::deck_read_failure(PRESENTATION_NOT_FOUND.to_string()));
        }
    };
    if let (Some(expected), Some(current)) = (client_revision, loaded_revision) {
        if expected != current {
            log::warn!(
                "slides save: stale revision for {presentation_id}: client {expected}, stored {current}"
            );
            return Err(super::save_target::stale_revision_rejection(
                expected, current,
            ));
        }
    }
    if let Some(name) = req.name {
        presentation.name = name;
    }
    if let Some(theme) = req.theme {
        presentation.theme = theme;
    }
    let order_before = crate::sections::slide_order_ids(&presentation.slides);
    super::diagram_save::apply_save_payload(&mut presentation, req.slides, req.diagram_updates)?;
    if let Err(code) = crate::timing_validate::validate_slides(&presentation.slides) {
        log::warn!("slides save: refusing invalid slide timing for {presentation_id}: {code}");
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": &code,
                "code": &code,
                "retryable": false
            })),
        ));
    }
    let sections_result = match req.sections {
        Some(sections) => crate::sections::normalize_requested(&presentation.slides, &sections),
        None => crate::sections::sync_after_save(
            &order_before,
            &presentation.slides,
            &presentation.sections,
        ),
    };
    match sections_result {
        Ok(sections) => presentation.sections = sections,
        Err(code) => {
            log::warn!("slides save: refusing invalid sections for {presentation_id}: {code}");
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "error": &code,
                    "code": &code,
                    "retryable": false
                })),
            ));
        }
    }
    let now = Utc::now();
    presentation.updated_at = if now.timestamp_millis() > presentation.updated_at.timestamp_millis()
    {
        now
    } else {
        presentation.updated_at + chrono::Duration::milliseconds(1)
    };
    let model_revision = presentation_revision(&presentation);

    let has_source_identity =
        presentation.source_bucket.is_some() || presentation.source_path.is_some();
    let mut source_binding = if loaded_revision.is_some() || has_source_identity {
        match load_source_binding(drive, &storage_owner, &presentation_id).await {
            Ok(binding) => binding,
            Err(error) => {
                log::warn!("slides save: source state unreadable for {presentation_id}: {error}");
                return Err(super::save_target::save_read_rejection(error));
            }
        }
    } else {
        None
    };
    if source_binding.is_none() {
        if let (Some(bucket), Some(path)) = (
            presentation.source_bucket.clone(),
            presentation.source_path.clone(),
        ) {
            let baseline = loaded_revision.unwrap_or(model_revision);
            source_binding = Some(SourceBinding {
                bucket,
                path,
                model_revision: Some(baseline),
                baseline_revision: Some(baseline),
                pending_edits: false,
                imported_at: Some(Utc::now()),
                ..SourceBinding::default()
            });
        }
    }
    if let Some(binding) = source_binding.as_mut() {
        let pending = binding.has_pending_edits(model_revision)
            || binding
                .baseline_revision
                .is_some_and(|baseline| baseline != model_revision);
        binding.model_revision = Some(model_revision);
        binding.pending_edits = pending;
        binding.updated_at = Some(Utc::now());
    }
    // #3270 — the write-back outcome, reported in the response.
    let mut write_back: Option<(SaveTargetInfo, &'static str, Option<&'static str>)> = None;
    let mut write_failure: Option<(&'static str, String)> = None;
    let mut response_code: Option<(&'static str, bool)> = None;
    let mut conflict: Option<SourceConflict> = None;
    // #3268 — what the PPTX patch preserved, re-emitted or refused.
    let mut patch: Option<PptxPatchReport> = None;
    if let Err(response) = save_revision::persist_deck(
        drive,
        &storage_owner,
        &presentation_id,
        &presentation,
        conditional_write,
        loaded_version.as_ref(),
        client_revision,
        loaded_revision,
    )
    .await
    {
        return Err(response);
    }
    let model_identity = SaveTargetInfo {
        bucket: "gbo".to_string(),
        path: format!(
            "{}/{}.json",
            get_user_presentations_path(&storage_owner),
            presentation_id
        ),
        // The deck model is the durable object itself, not a copy of an
        // opened file: the identity above is what the client must show.
        in_place: true,
    };
    // Save-back (#1710, #3268): preserved patches write back in place, rebuilt
    // packages go to the `.gbslides.pptx` sibling; the destination is
    // re-authorised against the tenant's buckets and the opened source version.
    // A failure here never discards the deck JSON saved above.
    // Save-back writes are re-authorised with the shared tenant gate, using
    // the instance default bucket plus the caller's personal/org buckets.
    // Comparing only the default bot's bucket refused valid org workspaces
    // such as pragmatismo.gborg/pragmatismo.gbai/... (#4250).
    let writable_bucket = presentation.source_bucket.as_deref().filter(|bucket| {
        botdrive::tenant_access::authorize(
            state.conn.as_ref(),
            botdrive::tenant_access::BucketRequest::new(
                &user.id,
                &state.bucket_name,
                *bucket,
            ),
        )
        .is_allowed()
    });
    let source_package_ok = if presentation.source_bucket.is_some()
        && presentation.source_path.is_some()
    {
        match load_presentation_pptx_checked(drive, &storage_owner, &presentation.id).await {
            Ok(_) => true,
            Err(error) => {
                let kind = storage_failure_kind(&error);
                let code = if kind == StorageFailureKind::Inaccessible {
                    "source_inaccessible"
                } else {
                    "source_read_failed"
                };
                log::warn!(
                    "slides save-back package read failed for {}: {error}",
                    presentation.id
                );
                write_failure = Some((code, "the preserved package could not be read; try again".to_string()));
                response_code = Some((code, kind == StorageFailureKind::Temporary));
                false
            }
        }
    } else {
        true
    };
    if source_package_ok {
        if let (Some(bucket), Some(path)) = (
            presentation.source_bucket.as_deref(),
            presentation.source_path.as_deref(),
        ) {
            // #3268/#4201 — the destination is re-authorised on every save and
            // the write is conditional on the version the editor opened.
            match crate::pptx::export_presentation_pptx(drive, &storage_owner, &presentation).await
            {
                Ok(exported) => {
                    let fidelity = exported.fidelity;
                    let reason = exported.reason;
                    let warning_codes = exported.patch.warning_codes();
                    patch = Some(exported.patch);
                    if exported.refused {
                        log::warn!(
                            "slides save-back refused for {bucket}/{path} ({warning_codes}); the source package is untouched"
                        );
                        let refusal_reason = reason.unwrap_or("patch_refused");
                        write_failure = Some((
                            refusal_reason,
                            format!("the original package cannot hold this edit ({warning_codes})"),
                        ));
                        response_code = Some((refusal_reason, exported.retryable));
                    } else {
                        let revoke = |bucket: &str, key: &str| match &state.revoke_links {
                            Some(revoke) => revoke(bucket, key),
                            None => botdrive::drive_handlers::revoke_links_for_pool(&state.conn, bucket, key),
                        };
                        match super::save_target::write_source_back(
                            drive,
                            bucket,
                            path,
                            &storage_owner,
                            &presentation_id,
                            writable_bucket,
                            exported.in_place,
                            exported.bytes,
                            &mut source_binding,
                            revoke,
                        )
                        .await
                        {
                            Ok(outcome) => {
                                if outcome.in_place {
                                    if let Some(binding) = source_binding.as_mut() {
                                        binding.baseline_revision = Some(model_revision);
                                        binding.pending_edits = false;
                                    }
                                }
                                if outcome.used_unique_copy {
                                    response_code = Some(("source_unique_copy", false));
                                }
                                log::info!(
                                    "slides save-back {bucket}/{}: {fidelity} package, in place: {} (reason: {})",
                                    outcome.target.path,
                                    outcome.in_place,
                                    reason.unwrap_or("none")
                                );
                                write_back = Some((outcome.target, fidelity, reason));
                            }
                            Err(error) => {
                                let code = error.code;
                                let retryable = error.retryable;
                                let conflict_details = error.conflict;
                                log::warn!(
                                    "slides save-back skipped for {bucket}/{path}: {code}: {}",
                                    error.detail
                                );
                                write_failure = Some((code, error.detail));
                                response_code = Some((code, retryable));
                                if conflict_details.is_some() {
                                    conflict = conflict_details;
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    log::warn!("slides save-back export failed for {bucket}/{path}: {e}");
                    let retryable = storage_failure_kind(&e) == StorageFailureKind::Temporary;
                    write_failure = Some(("export_failed", e));
                    response_code = Some(("export_failed", retryable));
                }
            }
        }
    }

    if let Some(binding) = source_binding.as_ref() {
        if let Err(error) =
            save_source_binding(drive, &storage_owner, &presentation_id, binding).await
        {
            log::warn!("slides save: source binding save failed for {presentation_id}: {error}");
            if response_code.is_none() {
                response_code = Some(("source_state_save_failed", true));
            }
        }
    }

    // Make the deck shareable from a fresh save.
    crate::access::ensure_deck_owner(&state, &presentation_id, &user);

    let mut response = match (write_back, write_failure) {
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
            let target = model_identity;
            let path = target.path.clone();
            PresentationSaveResponse::model_saved(
                presentation_id,
                target,
                format!("Saved to {path}"),
            )
        }
    };
    if let Some((code, retryable)) = response_code {
        response = response.with_failure_code(code, retryable);
    }
    if let Some(conflict) = conflict {
        response = response.with_conflict(conflict);
    }
    if let Some(binding) = source_binding.as_ref() {
        response = response.with_source_binding(binding);
    }
    response.model_revision = Some(model_revision);
    // #3268 — patch counters/warnings travel with the save response.
    match patch {
        Some(patch) => Ok(Json(response.with_patch(patch))),
        None => Ok(Json(response)),
    }
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod save_tests;
#[cfg(test)]
#[path = "save_revision_cas_tests.rs"]
mod revision_cas_tests;
#[path = "save_revision.rs"]
mod save_revision;
