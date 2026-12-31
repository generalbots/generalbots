//! #4545 — Request context, permissions and XRM/index maintenance for the
//! archive bucket handlers.

use axum::http::StatusCode;
use axum::response::Json;
use chrono::DateTime;
use diesel::prelude::*;
use diesel::sql_types::Text;

use botbasic_core::utils::BotDriveLocation;
use botcore::shared::state::AppState;
use botlib::traits::DriveRepository;
use botsecurity_auth::auth_api::types::AuthenticatedUser;

use crate::drive_types::FileScope;

use super::location::{
    build_targets, infer_bot_name_from_key, load_bot_location, normalize_archive_path,
    ArchiveTargets,
};
use super::types::*;

pub(super) struct ResolvedArchive {
    pub(super) uid: String,
    pub(super) caller_id: String,
    pub(super) bot_name: Option<String>,
    pub(super) targets: ArchiveTargets,
}

fn get_user_id(user: &AuthenticatedUser) -> String {
    if user.user_id.is_nil() {
        "default".to_string()
    } else {
        user.user_id.to_string()
    }
}

fn is_admin_user(user: &AuthenticatedUser) -> bool {
    user.is_admin() || user.is_super_admin()
}

pub(super) fn is_platform_admin(state: &AppState, user: &AuthenticatedUser) -> bool {
    crate::tenant_access::is_platform_admin(
        &state.conn,
        &get_user_id(user),
        user.email.as_deref(),
        user.is_super_admin(),
    )
}

fn effective_uid(
    state: &AppState,
    user: &AuthenticatedUser,
    requested: Option<&str>,
) -> String {
    if is_platform_admin(state, user) {
        requested
            .map(str::to_string)
            .unwrap_or_else(|| get_user_id(user))
    } else {
        get_user_id(user)
    }
}

pub(super) fn error_response(error: ArchiveError) -> (StatusCode, Json<serde_json::Value>) {
    let status = match &error {
        ArchiveError::BadRequest(_) => StatusCode::BAD_REQUEST,
        ArchiveError::Forbidden(_) => StatusCode::FORBIDDEN,
        ArchiveError::NotFound(_) => StatusCode::NOT_FOUND,
        ArchiveError::Conflict(_) => StatusCode::CONFLICT,
        ArchiveError::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
        ArchiveError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    log::warn!("drive gbarchive error ({}): {}", status.as_u16(), error.detail());
    (
        status,
        Json(serde_json::json!({
            "error": error.public_message(),
            "code": error.code()
        })),
    )
}

pub(super) fn get_drive(state: &AppState) -> Result<&dyn DriveRepository, ArchiveError> {
    state
        .drive
        .as_deref()
        .ok_or_else(|| ArchiveError::Unavailable("Drive storage is not configured".to_string()))
}

fn resolve_bucket_for_archive(
    state: &AppState,
    user: &AuthenticatedUser,
    override_bucket: Option<&str>,
    scope: &FileScope,
    uid: &str,
    location: Option<&BotDriveLocation>,
) -> Result<String, ArchiveError> {
    let caller_id = get_user_id(user);
    let personal = crate::user_scope::get_user_bucket(uid);
    if let Some(candidate) = override_bucket
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        let user_scope_override =
            matches!(scope, &FileScope::User) && candidate != personal.as_str();
        if !user_scope_override {
            if !is_platform_admin(state, user) {
                let allowed = crate::tenant_access::allowed_buckets(
                    &state.conn,
                    &caller_id,
                    user.email.as_deref(),
                    &state.bucket_name,
                );
                if !allowed.iter().any(|bucket| bucket == candidate) {
                    return Err(ArchiveError::Forbidden(
                        "Access denied for this bucket".to_string(),
                    ));
                }
            }
            return Ok(candidate.to_string());
        }
    }
    let chosen = match scope {
        FileScope::User => personal,
        FileScope::Bot => location
            .map(|loc| loc.bucket.clone())
            .filter(|bucket| !bucket.is_empty())
            .unwrap_or_else(|| state.bucket_name.clone()),
    };
    if chosen.is_empty() {
        return Err(ArchiveError::BadRequest(
            "No bucket specified".to_string(),
        ));
    }
    if !is_platform_admin(state, user) {
        let allowed = crate::tenant_access::allowed_buckets(
            &state.conn,
            &caller_id,
            user.email.as_deref(),
            &state.bucket_name,
        );
        if !allowed.iter().any(|bucket| bucket == &chosen) {
            return Err(ArchiveError::Forbidden(
                "Access denied for this bucket".to_string(),
            ));
        }
    }
    Ok(chosen)
}

pub(super) fn resolve_archive(
    state: &AppState,
    user: &AuthenticatedUser,
    bucket_override: Option<&str>,
    scope: FileScope,
    requested_uid: Option<&str>,
    bot_hint: Option<&str>,
    raw_path: Option<&str>,
) -> Result<ResolvedArchive, ArchiveError> {
    let caller_id = get_user_id(user);
    let uid = effective_uid(state, user, requested_uid);
    let normalized_hint = raw_path.and_then(|raw| normalize_archive_path(raw).ok());
    let inferred_bot = normalized_hint
        .as_deref()
        .and_then(infer_bot_name_from_key);
    let bot_name = bot_hint
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or(inferred_bot)
        .or_else(|| user.metadata.get("bot_name").cloned());
    let location = match bot_name.as_deref() {
        Some(name) => state
            .conn
            .get()
            .ok()
            .and_then(|mut conn| load_bot_location(&mut conn, name)),
        None => None,
    };
    let active_bucket = resolve_bucket_for_archive(
        state,
        user,
        bucket_override,
        &scope,
        &uid,
        location.as_ref(),
    )?;
    let use_location = active_bucket.ends_with(".gborg") || matches!(scope, FileScope::Bot);
    let location_ref = if use_location {
        location.as_ref()
    } else {
        None
    };
    let bot_workspace_prefix = location_ref
        .map(|loc| loc.bot_prefix.clone())
        .unwrap_or_default();
    let bot_drive_prefix = location_ref
        .map(|loc| loc.key_prefix.clone())
        .unwrap_or_default();
    let path_in_workspace = |path: &str| {
        !bot_workspace_prefix.is_empty()
            && (path.starts_with(bot_workspace_prefix.as_str())
                || path
                    .split('/')
                    .next()
                    .is_some_and(|segment| segment.ends_with(".gbdrive")))
    };
    let active_prefix = match scope {
        FileScope::User => crate::user_scope::resolve_key_prefix(&scope, &uid),
        FileScope::Bot => match normalized_hint.as_deref() {
            Some(path) if path_in_workspace(path) => bot_workspace_prefix.clone(),
            Some(_) => bot_drive_prefix.clone(),
            None if !bot_workspace_prefix.is_empty() => bot_workspace_prefix.clone(),
            None => bot_drive_prefix.clone(),
        },
    };
    let key_hint = normalized_hint.unwrap_or_default();
    let targets = build_targets(&active_bucket, &active_prefix, &key_hint, location_ref);
    Ok(ResolvedArchive {
        uid,
        caller_id,
        bot_name,
        targets,
    })
}

pub(super) fn ensure_permission(
    state: &AppState,
    user: &AuthenticatedUser,
    resolved: &ResolvedArchive,
    bucket: &str,
    key: &str,
) -> Result<(), ArchiveError> {
    if is_admin_user(user) || is_platform_admin(state, user) {
        return Ok(());
    }
    if crate::tenant_access::path_belongs_to_owner(key, &resolved.caller_id) {
        return Ok(());
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|error| ArchiveError::Unavailable(format!("db pool: {error}")))?;
    if crate::drive_handlers::caller_may_write_shared(&mut conn, &resolved.uid, user, bucket, key)
    {
        return Ok(());
    }
    Err(ArchiveError::Forbidden(
        "Access denied for this path".to_string(),
    ))
}

pub(super) fn actor_for(user: &AuthenticatedUser) -> ArchiveActor {
    let (id, email) = crate::storage_ledger::user_identity(Some(user));
    ArchiveActor { id, email }
}

pub(super) fn validate_retention(raw: Option<&str>) -> Result<Option<String>, ArchiveError> {
    match raw.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => {
            DateTime::parse_from_rfc3339(value).map_err(|_| {
                ArchiveError::BadRequest(
                    "retention_until must be an RFC3339 timestamp".to_string(),
                )
            })?;
            Ok(Some(value.to_string()))
        }
        None => Ok(None),
    }
}

pub(super) fn retarget_xrm_links(
    state: &AppState,
    old_bucket: &str,
    old_key: &str,
    new_bucket: &str,
    new_key: &str,
    relative_path: &str,
) -> u64 {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("drive gbarchive xrm retarget skipped (db pool error): {error}");
            return 0;
        }
    };
    let mut updated = 0u64;
    let attachments = diesel::sql_query(
        "UPDATE xrm_attachments SET bucket = $3, object_key = $4 \
         WHERE bucket = $1 AND object_key = $2",
    )
    .bind::<Text, _>(old_bucket)
    .bind::<Text, _>(old_key)
    .bind::<Text, _>(new_bucket)
    .bind::<Text, _>(new_key)
    .execute(&mut conn);
    match attachments {
        Ok(count) => updated = updated.saturating_add(count as u64),
        Err(error) => {
            log::warn!("drive gbarchive xrm_attachments retarget failed: {error}");
        }
    }
    let deals = diesel::sql_query(
        "UPDATE xrm_deals \
         SET custom_fields = jsonb_set( \
               jsonb_set(COALESCE(custom_fields, '{}'::jsonb), \
                         '{archive_bucket}', to_jsonb($3::text), true), \
               '{archive_path}', to_jsonb($4::text), true), \
             updated_at = NOW() \
         WHERE custom_fields->>'archive_bucket' = $1 \
           AND custom_fields->>'archive_path' = $2",
    )
    .bind::<Text, _>(old_bucket)
    .bind::<Text, _>(relative_path)
    .bind::<Text, _>(new_bucket)
    .bind::<Text, _>(relative_path)
    .execute(&mut conn);
    match deals {
        Ok(count) => updated = updated.saturating_add(count as u64),
        Err(error) => {
            log::warn!("drive gbarchive xrm_deals retarget failed: {error}");
        }
    }
    updated
}

pub(super) fn remove_active_index_row(state: &AppState, key: &str) {
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("drive gbarchive index cleanup skipped (db pool error): {error}");
            return;
        }
    };
    if let Err(error) =
        diesel::sql_query("DELETE FROM drive_files WHERE file_path = $1 OR path = $1")
            .bind::<Text, _>(key)
            .execute(&mut conn)
    {
        log::warn!("drive gbarchive index cleanup failed for {key}: {error}");
    }
}
