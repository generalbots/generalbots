//! #4848: authorized, revision-checked owning-theme edits, preserving PPTX parts.
use crate::{
    auth::SlidesUser,
    storage::*,
    types::{presentation_revision, Presentation, SourceVersion},
    SlidesState,
};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use botslides_core::theme::{resolve_theme_accent, ThemeAccentEdit, ThemeAccentSnapshot};
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::Arc;

type Failure = (StatusCode, Json<Value>);
fn apply_theme_delta(
    deck: &mut Presentation,
    before: &Presentation,
    after: &Presentation,
) -> Result<(), Failure> {
    if deck.slides.len() != before.slides.len() || before.slides.len() != after.slides.len() {
        return Err(failure(
            StatusCode::CONFLICT,
            "theme_model_alignment_failed",
        ));
    }
    for ((stored, old), new) in deck
        .slides
        .iter_mut()
        .zip(&before.slides)
        .zip(&after.slides)
    {
        if stored.elements.len() != old.elements.len() || old.elements.len() != new.elements.len() {
            return Err(failure(
                StatusCode::CONFLICT,
                "theme_model_alignment_failed",
            ));
        }
        for ((element, old), new) in stored
            .elements
            .iter_mut()
            .zip(&old.elements)
            .zip(&new.elements)
        {
            if serde_json::to_value(&old.style).ok() != serde_json::to_value(&new.style).ok() {
                element.style = new.style.clone();
            }
            if old.content.html != new.content.html {
                element.content.html = new.content.html.clone();
            }
        }
        if serde_json::to_value(&old.background).ok() != serde_json::to_value(&new.background).ok()
        {
            stored.background = new.background.clone();
        }
    }
    deck.theme = after.theme.clone();
    Ok(())
}
fn failure(status: StatusCode, code: &str) -> Failure {
    (
        status,
        Json(json!({"error": code, "success": false, "save": "not-saved"})),
    )
}

fn write_failure(error: ConditionalWriteError) -> Failure {
    match error {
        ConditionalWriteError::Conflict { .. } => {
            failure(StatusCode::CONFLICT, "source_version_conflict")
        }
        ConditionalWriteError::MissingPrecondition => failure(
            StatusCode::PRECONDITION_REQUIRED,
            "source_precondition_required",
        ),
        ConditionalWriteError::Unsupported => failure(
            StatusCode::SERVICE_UNAVAILABLE,
            "source_conditional_unavailable",
        ),
        ConditionalWriteError::Failed(detail) => {
            if storage_failure_kind(&detail) == StorageFailureKind::Inaccessible {
                return failure(StatusCode::FORBIDDEN, "storage_inaccessible");
            }
            failure(StatusCode::SERVICE_UNAVAILABLE, "source_write_unavailable")
        }
    }
}

fn read_failure(error: &str, missing: &'static str, unavailable: &'static str) -> Failure {
    match storage_failure_kind(error) {
        StorageFailureKind::Missing => failure(StatusCode::NOT_FOUND, missing),
        StorageFailureKind::Inaccessible => failure(StatusCode::FORBIDDEN, "storage_inaccessible"),
        StorageFailureKind::Temporary => failure(StatusCode::SERVICE_UNAVAILABLE, unavailable),
    }
}

#[derive(Deserialize)]
pub struct ThemeQuery {
    pub presentation_id: String,
    pub token: Option<String>,
    pub theme_id: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeWrite {
    pub presentation_id: String,
    pub edit: ThemeAccentEdit,
    pub shared_master_ids: Vec<String>,
}
async fn source<D: DriveOps>(
    state: &SlidesState<D>,
    user: &SlidesUser,
    id: &str,
    write: bool,
) -> Result<(String, Presentation, Vec<u8>), Failure> {
    let scope = crate::access::resolve_deck_scope_with_own(state, id, user).await;
    if (write && !scope.can_write()) || !scope.can_read() {
        return Err(failure(StatusCode::FORBIDDEN, "slides_acl_denied"));
    }
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| failure(StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"))?;
    let deck = load_presentation_by_id(drive, &scope.storage_owner, id)
        .await
        .map_err(|error| {
            read_failure(
                &error,
                "presentation_unavailable",
                "presentation_read_unavailable",
            )
        })?;
    let bytes = load_presentation_pptx_checked(drive, &scope.storage_owner, id)
        .await
        .map_err(|error| read_failure(&error, "source_not_found", "source_read_unavailable"))?
        .ok_or_else(|| failure(StatusCode::CONFLICT, "source_unavailable"))?;
    Ok((scope.storage_owner, deck, bytes))
}
fn snapshot(
    bytes: &[u8],
    revision: u64,
    token: &str,
    theme_id: Option<&str>,
) -> Result<ThemeAccentSnapshot, Failure> {
    crate::pptx::MasterChain::theme_snapshot_for_token(bytes, revision, token, theme_id)
        .map_err(|code| failure(StatusCode::UNPROCESSABLE_ENTITY, &code))
}
fn slide_order(bytes: &[u8]) -> Result<Vec<String>, Failure> {
    crate::pptx::order::slide_order(bytes)
        .map(|slides| slides.into_iter().map(|slide| slide.part).collect())
        .map_err(|_| {
            failure(
                StatusCode::UNPROCESSABLE_ENTITY,
                "theme_slide_order_unavailable",
            )
        })
}
pub async fn read<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(query): Query<ThemeQuery>,
) -> Result<Json<Value>, Failure> {
    let (_, deck, bytes) = source(&state, &user, &query.presentation_id, false).await?;
    let token = query.token.as_deref().unwrap_or("accent1");
    Ok(Json(
        json!({"snapshot": snapshot(&bytes, presentation_revision(&deck), token, query.theme_id.as_deref())?, "slide_order": slide_order(&bytes)?, "token": token, "theme_id": query.theme_id}),
    ))
}
pub async fn write<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(request): Json<ThemeWrite>,
) -> Result<Json<Value>, Failure> {
    let (owner, mut deck, bytes) = source(&state, &user, &request.presentation_id, true).await?;
    let order = slide_order(&bytes)?;
    let token = request.edit.token.clone();
    let theme_id = request.edit.theme_id.clone();
    let graph = snapshot(
        &bytes,
        presentation_revision(&deck),
        &token,
        Some(&theme_id),
    )?;
    let preview = resolve_theme_accent(&graph, &request.edit).map_err(|code| {
        let status = if code == botslides_core::theme::ThemeAccentError::StaleRevision {
            StatusCode::CONFLICT
        } else {
            StatusCode::UNPROCESSABLE_ENTITY
        };
        failure(status, &format!("{code:?}"))
    })?;
    if request.shared_master_ids != preview.shared_master_ids {
        return Err(failure(StatusCode::CONFLICT, "theme_scope_changed"));
    }
    let drive = state
        .drive
        .as_ref()
        .ok_or_else(|| failure(StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"))?;
    let mut binding = load_source_binding(drive, &owner, &deck.id)
        .await
        .map_err(|error| {
            read_failure(
                &error,
                "source_binding_not_found",
                "source_state_unavailable",
            )
        })?;
    if binding
        .as_ref()
        .is_some_and(|b| b.has_pending_edits(graph.revision))
    {
        return Err(failure(StatusCode::CONFLICT, "save_pending_edits_first"));
    }
    let patched =
        crate::pptx::MasterChain::prepare_theme_package(&bytes, graph.revision, &[request.edit])
            .map_err(|code| failure(StatusCode::UNPROCESSABLE_ENTITY, &code))?;
    // Reimport resolves existing scheme references using the edited theme;
    // direct fills, notes and inherited art are read from untouched source parts.
    let refreshed = crate::pptx::load_pptx(&patched)
        .map_err(|_| failure(StatusCode::UNPROCESSABLE_ENTITY, "theme_reopen_failed"))?;
    let before = crate::pptx::load_pptx(&bytes)
        .map_err(|_| failure(StatusCode::UNPROCESSABLE_ENTITY, "theme_reopen_failed"))?;
    apply_theme_delta(&mut deck, &before, &refreshed)?;
    let bucket = deck
        .source_bucket
        .clone()
        .ok_or_else(|| failure(StatusCode::CONFLICT, "source_identity_required"))?;
    let path = deck
        .source_path
        .clone()
        .ok_or_else(|| failure(StatusCode::CONFLICT, "source_identity_required"))?;
    if binding
        .as_ref()
        .is_none_or(|b| b.bucket != bucket || b.path != path)
    {
        return Err(failure(StatusCode::CONFLICT, "source_identity_mismatch"));
    }
    let writable = botdrive::tenant_access::authorize(
        state.conn.as_ref(),
        botdrive::tenant_access::BucketRequest::new(&user.id, &state.bucket_name, &bucket),
    )
    .is_allowed();
    if !writable {
        return Err(failure(StatusCode::FORBIDDEN, "source_forbidden"));
    }
    let revoke = |bucket: &str, key: &str| {
        botdrive::drive_handlers::revoke_links_for_pool(&state.conn, bucket, key)
    };
    let expected = binding
        .as_ref()
        .map(crate::types::SourceBinding::source_version)
        .filter(SourceVersion::is_known)
        .ok_or_else(|| write_failure(ConditionalWriteError::MissingPrecondition))?;
    let version = write_source_object(
        drive,
        &bucket,
        &path,
        patched.clone(),
        Some(&expected),
        revoke,
    )
    .await
    .map_err(write_failure)?;
    if let Some(binding) = binding.as_mut() {
        binding.apply_source_version(&version);
    }
    deck.updated_at = chrono::Utc::now().max(deck.updated_at + chrono::Duration::milliseconds(1));
    let revision = presentation_revision(&deck);
    save_presentation_pptx(drive, &owner, &deck.id, &patched)
        .await
        .map_err(|_| failure(StatusCode::SERVICE_UNAVAILABLE, "theme_cache_write_failed"))?;
    save_presentation_to_drive(drive, &owner, &deck)
        .await
        .map_err(|_| failure(StatusCode::SERVICE_UNAVAILABLE, "theme_model_write_failed"))?;
    if let Some(binding) = binding.as_mut() {
        binding.model_revision = Some(revision);
        binding.baseline_revision = Some(revision);
        binding.pending_edits = false;
        save_source_binding(drive, &owner, &deck.id, binding)
            .await
            .map_err(|_| {
                failure(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "theme_binding_write_failed",
                )
            })?;
    }
    cache_presentation_bytes(&deck.id, patched.clone()).await;
    Ok(Json(
        json!({"success": true, "fidelity": "preserved", "target": {"bucket": bucket, "path": path, "in_place": true}, "snapshot": snapshot(&patched, revision, &token, Some(&theme_id))?, "slide_order": order, "preview": preview, "presentation": deck, "token": token, "theme_id": theme_id}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_source_write_reports_preconditions_and_storage_failures_separately() {
        for (error, status, code) in [
            (
                ConditionalWriteError::Conflict {
                    current: SourceVersion::default(),
                },
                StatusCode::CONFLICT,
                "source_version_conflict",
            ),
            (
                ConditionalWriteError::MissingPrecondition,
                StatusCode::PRECONDITION_REQUIRED,
                "source_precondition_required",
            ),
            (
                ConditionalWriteError::Unsupported,
                StatusCode::SERVICE_UNAVAILABLE,
                "source_conditional_unavailable",
            ),
            (
                ConditionalWriteError::Failed("private storage diagnostic".into()),
                StatusCode::SERVICE_UNAVAILABLE,
                "source_write_unavailable",
            ),
            (
                ConditionalWriteError::Failed("403 private storage diagnostic".into()),
                StatusCode::FORBIDDEN,
                "storage_inaccessible",
            ),
        ] {
            let (actual, Json(body)) = write_failure(error);
            assert_eq!(actual, status);
            assert_eq!(
                body,
                json!({"error": code, "success": false, "save": "not-saved"})
            );
        }
    }
}
