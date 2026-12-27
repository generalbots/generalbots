//! #4545 — HTTP surface for the mirrored `{branch}.gbarchive` archive bucket.
//!
//! Routes are exposed through [`configure`] so the central API router can
//! merge them next to the other `/api/files/*` routes without duplicating
//! handler wiring:
//! * `GET  /api/files/archive/location`
//! * `GET  /api/files/archive/list`
//! * `POST /api/files/archive/move`
//! * `POST /api/files/archive/restore`
//! * `GET  /api/files/archive/audit`

use std::sync::Arc;

use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::response::Json;
use axum::routing::{get, post};
use axum::Router;
use chrono::Utc;

use botcore::shared::state::AppState;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

use super::handlers_context::{
    actor_for, ensure_permission, error_response, get_drive, remove_active_index_row,
    resolve_archive, retarget_xrm_links, validate_retention,
};
use super::listing::{list_archive_audit, list_archive_objects};
use super::location::{
    ensure_archivable_key, normalize_archive_path, resolve_active_key,
};
use super::service_move::move_to_archive;
use super::service_restore::restore_from_archive;
use super::types::*;

pub fn configure() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/files/archive/location", get(archive_location))
        .route("/api/files/archive/list", get(list_archive_bucket))
        .route("/api/files/archive/move", post(archive_move))
        .route("/api/files/archive/restore", post(archive_restore))
        .route("/api/files/archive/audit", get(list_archive_bucket_audit))
}

pub async fn archive_location(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ArchiveLocationQuery>,
) -> Result<Json<ArchiveLocationResponse>, (StatusCode, Json<serde_json::Value>)> {
    let scope = query.scope.unwrap_or_default();
    let resolved = resolve_archive(
        &state,
        &user,
        query.bucket.as_deref(),
        scope,
        query.user_id.as_deref(),
        query.bot.as_deref(),
        query.path.as_deref(),
    )
    .map_err(error_response)?;
    Ok(Json(ArchiveLocationResponse {
        success: true,
        active_bucket: resolved.targets.active_bucket,
        archive_bucket: resolved.targets.archive_bucket,
        workspace: resolved.targets.workspace,
        active_prefix: resolved.targets.active_prefix,
        archive_prefix: resolved.targets.archive_prefix,
        bot: resolved.bot_name,
        is_org: resolved.targets.is_org,
    }))
}

pub async fn list_archive_bucket(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ArchiveListQuery>,
) -> Result<Json<ArchiveListResponse>, (StatusCode, Json<serde_json::Value>)> {
    let scope = query.scope.unwrap_or_default();
    let resolved = resolve_archive(
        &state,
        &user,
        query.bucket.as_deref(),
        scope,
        query.user_id.as_deref(),
        query.bot.as_deref(),
        query.path.as_deref(),
    )
    .map_err(error_response)?;
    let filter_path = match query
        .path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(raw) => {
            let normalized = normalize_archive_path(raw).map_err(error_response)?;
            let prefix = resolved.targets.active_prefix.trim_start_matches('/');
            Some(if prefix.is_empty() {
                normalized
            } else {
                normalized
                    .strip_prefix(prefix)
                    .unwrap_or(&normalized)
                    .to_string()
            })
        }
        None => None,
    };
    let drive = get_drive(&state).map_err(error_response)?;
    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(ARCHIVE_LIST_PAGE_DEFAULT);
    let data = list_archive_objects(
        drive,
        &resolved.targets.archive_bucket,
        &resolved.targets.active_prefix,
        filter_path.as_deref(),
        query.query.as_deref(),
        page,
        page_size,
    )
    .await
    .map_err(error_response)?;
    Ok(Json(ArchiveListResponse {
        success: true,
        active_bucket: resolved.targets.active_bucket,
        archive_bucket: resolved.targets.archive_bucket,
        workspace: resolved.targets.workspace,
        active_prefix: resolved.targets.active_prefix,
        archive_prefix: resolved.targets.archive_prefix,
        path: filter_path,
        query: query
            .query
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        page: data.page,
        page_size: data.page_size,
        total: data.total,
        has_more: data.has_more,
        items: data
            .items
            .into_iter()
            .map(ArchiveListItemResponse::from)
            .collect(),
    }))
}

pub async fn archive_move(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ArchiveMoveBody>,
) -> Result<Json<ArchiveMoveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let scope = body.scope.clone().unwrap_or_default();
    let resolved = resolve_archive(
        &state,
        &user,
        body.bucket.as_deref(),
        scope,
        body.user_id.as_deref(),
        body.bot.as_deref(),
        Some(&body.path),
    )
    .map_err(error_response)?;
    let (active_key, relative_path) =
        resolve_active_key(&body.path, &resolved.targets.active_prefix).map_err(error_response)?;
    ensure_archivable_key(&active_key).map_err(error_response)?;
    let active_bucket = resolved.targets.active_bucket.clone();
    let archive_bucket = resolved.targets.archive_bucket.clone();
    let archive_key = active_key.clone();
    ensure_permission(&state, &user, &resolved, &active_bucket, &active_key)
        .map_err(error_response)?;
    let retention_until =
        validate_retention(body.retention_until.as_deref()).map_err(error_response)?;
    let input = ArchiveMoveInput {
        active_bucket: active_bucket.clone(),
        active_key: active_key.clone(),
        relative_path: relative_path.clone(),
        archive_bucket: archive_bucket.clone(),
        archive_key: archive_key.clone(),
        actor: actor_for(&user),
        reason: body.reason,
        record_link: body.record_link,
        retention_until,
        dry_run: body.dry_run.unwrap_or(false),
    };
    let drive = get_drive(&state).map_err(error_response)?;
    let outcome = move_to_archive(drive, &input, Utc::now())
        .await
        .map_err(error_response)?;
    let mut xrm_links_updated = 0u64;
    if !outcome.dry_run && !outcome.conflict {
        xrm_links_updated = retarget_xrm_links(
            &state,
            &active_bucket,
            &active_key,
            &archive_bucket,
            &archive_key,
            &relative_path,
        );
        remove_active_index_row(&state, &active_key);
    }
    Ok(Json(ArchiveMoveResponse {
        success: true,
        dry_run: outcome.dry_run,
        conflict: outcome.conflict,
        action: "move-to-archive".to_string(),
        source_bucket: active_bucket,
        source_key: active_key,
        archive_bucket,
        archive_key,
        original_path: outcome.metadata.original_path.clone(),
        archive_path: outcome.metadata.original_path,
        size: outcome.metadata.size,
        checksum_sha256: outcome.metadata.checksum_sha256.clone(),
        etag: outcome.etag.or(outcome.metadata.etag),
        metadata_key: outcome.metadata_key,
        audit_id: outcome.audit_id,
        audit_key: outcome.audit_key,
        retention_until: outcome.metadata.retention_until,
        xrm_links_updated,
    }))
}

pub async fn archive_restore(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ArchiveRestoreBody>,
) -> Result<Json<ArchiveRestoreResponse>, (StatusCode, Json<serde_json::Value>)> {
    let scope = body.scope.clone().unwrap_or_default();
    let resolved = resolve_archive(
        &state,
        &user,
        body.bucket.as_deref(),
        scope,
        body.user_id.as_deref(),
        body.bot.as_deref(),
        Some(&body.path),
    )
    .map_err(error_response)?;
    let (active_key, relative_path) =
        resolve_active_key(&body.path, &resolved.targets.active_prefix).map_err(error_response)?;
    ensure_archivable_key(&active_key).map_err(error_response)?;
    let active_bucket = resolved.targets.active_bucket.clone();
    let archive_bucket = resolved.targets.archive_bucket.clone();
    let archive_key = active_key.clone();
    ensure_permission(&state, &user, &resolved, &active_bucket, &active_key)
        .map_err(error_response)?;
    let input = ArchiveRestoreInput {
        active_bucket: active_bucket.clone(),
        active_key: active_key.clone(),
        relative_path: relative_path.clone(),
        archive_bucket: archive_bucket.clone(),
        archive_key: archive_key.clone(),
        actor: actor_for(&user),
        reason: body.reason,
        record_link: body.record_link,
        overwrite: body.overwrite.unwrap_or(false),
        dry_run: body.dry_run.unwrap_or(false),
    };
    let drive = get_drive(&state).map_err(error_response)?;
    let outcome = restore_from_archive(drive, &input, Utc::now())
        .await
        .map_err(error_response)?;
    let mut xrm_links_updated = 0u64;
    if !outcome.dry_run && !outcome.conflict {
        xrm_links_updated = retarget_xrm_links(
            &state,
            &archive_bucket,
            &archive_key,
            &active_bucket,
            &active_key,
            &relative_path,
        );
    }
    Ok(Json(ArchiveRestoreResponse {
        success: true,
        dry_run: outcome.dry_run,
        conflict: outcome.conflict,
        action: "restore-from-archive".to_string(),
        archive_bucket,
        archive_key,
        restored_bucket: active_bucket,
        restored_key: active_key,
        restored_path: relative_path,
        original_path: outcome.metadata.original_path,
        size: outcome.metadata.size,
        checksum_sha256: outcome.metadata.checksum_sha256.clone(),
        etag: outcome.etag.or(outcome.metadata.etag),
        metadata_key: outcome.metadata_key,
        audit_id: outcome.audit_id,
        audit_key: outcome.audit_key,
        xrm_links_updated,
    }))
}

pub async fn list_archive_bucket_audit(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ArchiveAuditQuery>,
) -> Result<Json<ArchiveAuditResponse>, (StatusCode, Json<serde_json::Value>)> {
    let scope = query.scope.unwrap_or_default();
    let resolved = resolve_archive(
        &state,
        &user,
        query.bucket.as_deref(),
        scope,
        query.user_id.as_deref(),
        query.bot.as_deref(),
        query.path.as_deref(),
    )
    .map_err(error_response)?;
    let drive = get_drive(&state).map_err(error_response)?;
    let limit = query.limit.unwrap_or(ARCHIVE_AUDIT_LIMIT_DEFAULT);
    let events = list_archive_audit(drive, &resolved.targets.archive_bucket, limit)
        .await
        .map_err(error_response)?;
    Ok(Json(ArchiveAuditResponse {
        success: true,
        archive_bucket: resolved.targets.archive_bucket,
        count: events.len(),
        items: events,
    }))
}
