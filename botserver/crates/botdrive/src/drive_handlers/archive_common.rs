//! #4663 — Shared plumbing for archive HTTP handlers: scope resolution,
//! bounded object reads, ledger-backed writes and typed issue responses.

use super::archive_safe::*;
use super::archive_types::*;
use super::*;

pub(crate) fn archive_issue_response(
    issue: ArchiveIssue,
) -> (StatusCode, Json<serde_json::Value>) {
    let status = match issue.code {
        "budget_exceeded" => StatusCode::PAYLOAD_TOO_LARGE,
        "not_found" => StatusCode::NOT_FOUND,
        "conflict" => StatusCode::CONFLICT,
        "unsupported_format" | "codec_unavailable" | "multi_volume_archive"
        | "document_container_not_archive" | "encrypted_archive" | "password_required"
        | "corrupt_archive" | "truncated_archive" => StatusCode::UNPROCESSABLE_ENTITY,
        _ => StatusCode::BAD_REQUEST,
    };
    warn!("drive archive error ({}): {}", issue.code, issue.message);
    (
        status,
        Json(serde_json::json!({
            "error": issue.message,
            "code": issue.code
        })),
    )
}

pub(super) struct ArchiveScope {
    pub bucket: String,
    pub uid: String,
    pub prefix: String,
}

pub(super) fn resolve_archive_scope(
    state: &AppState,
    user: &AuthenticatedUser,
    bucket: Option<&str>,
    scope: Option<&FileScope>,
    user_id: Option<&str>,
) -> Result<ArchiveScope, (StatusCode, Json<serde_json::Value>)> {
    let scope = scope.cloned().unwrap_or_default();
    let uid = effective_uid(state, user, user_id);
    let bucket = resolve_bucket(state, bucket, &scope, Some(uid.as_str()), None, user)?;
    let prefix = resolve_scope_prefix(&scope, &uid);
    Ok(ArchiveScope { bucket, uid, prefix })
}

pub(super) fn ensure_owned_key(
    state: &AppState,
    user: &AuthenticatedUser,
    key: &str,
    uid: &str,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if !crate::tenant_access::path_belongs_to_owner(key, uid)
        && !is_platform_admin(state, user)
    {
        return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
    }
    Ok(())
}

pub(super) async fn read_archive_source(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    bucket: Option<&str>,
    path: &str,
    scope: Option<&FileScope>,
    user_id: Option<&str>,
) -> Result<(ArchiveScope, String, Vec<u8>), (StatusCode, Json<serde_json::Value>)> {
    let resolved = resolve_archive_scope(state, user, bucket, scope, user_id)?;
    let trimmed = path.trim().trim_matches('/');
    let clean = safe_entry_path(trimmed, false).map_err(archive_issue_response)?;
    let key = scoped_key(&resolved.prefix, &clean);
    ensure_owned_key(state, user, &key, &resolved.uid)?;
    let drive = get_drive(state)?;
    if let Ok(Some(meta)) = drive.get_object_metadata(&resolved.bucket, &key).await {
        if meta.size > ARCHIVE_MAX_SOURCE_BYTES {
            return Err(archive_issue_response(ArchiveIssue::new(
                "budget_exceeded",
                format!(
                    "Archive is larger than the {} MiB source budget",
                    ARCHIVE_MAX_SOURCE_BYTES / (1024 * 1024)
                ),
            )));
        }
    }
    let data = drive
        .get_object(&resolved.bucket, &key)
        .await
        .map_err(|error| {
            warn!("drive archive source read failed for {key}: {error}");
            err(StatusCode::NOT_FOUND, "File not found")
        })?;
    if data.len() as u64 > ARCHIVE_MAX_SOURCE_BYTES {
        return Err(archive_issue_response(ArchiveIssue::new(
            "budget_exceeded",
            format!(
                "Archive is larger than the {} MiB source budget",
                ARCHIVE_MAX_SOURCE_BYTES / (1024 * 1024)
            ),
        )));
    }
    Ok((resolved, clean, data))
}

pub(super) async fn write_archive_object(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    scope: &FileScope,
    uid: &str,
    bucket: &str,
    key: &str,
    data: Vec<u8>,
    overwrite: bool,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(state)?;
    let old_size = if overwrite {
        drive
            .get_object_metadata(bucket, key)
            .await
            .ok()
            .flatten()
            .map(|meta| meta.size)
            .unwrap_or(0)
    } else {
        0
    };
    let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(user));
    let reservation = crate::storage_ledger::reserve_write(
        &state.conn,
        bucket,
        key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
        data.len() as u64,
        old_size,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;
    if let Err(error) = revoke_links_for_key(state, bucket, key) {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err(error);
    }
    if overwrite {
        let snapshot = snapshot_before_write(drive, bucket, key, scope, uid).await;
        if let Err(error) = require_previous_revision(snapshot) {
            crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
            return Err(error);
        }
    }
    let mut created_bucket = false;
    loop {
        match drive.put_object(bucket, key, data.clone(), None).await {
            Ok(()) => {
                crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
                invalidate_quota();
                return Ok(());
            }
            Err(error) if !created_bucket && error.contains("NoSuchBucket") => {
                if let Err(create_error) = drive.create_bucket_if_not_exists(bucket).await {
                    warn!("drive archive bucket create failed for {bucket}: {create_error}");
                }
                created_bucket = true;
            }
            Err(error) => {
                warn!("drive archive write failed for {key}: {error}");
                crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
                return Err(err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Could not write the file to Drive",
                ));
            }
        }
    }
}

pub(super) fn audit_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
