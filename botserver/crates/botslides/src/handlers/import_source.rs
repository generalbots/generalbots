//! #4201 — server-side Drive source resolution and typed storage/conflict
//! rejections for Slides imports.

use crate::storage::{
    content_digest, storage_failure_kind, DriveOps, StorageFailureKind,
};
use crate::types::{SourceConflict, SourceVersion};
use crate::SlidesState;
use axum::{http::StatusCode, Json};
use botdrive::tenant_access::path_belongs_to_owner;

type Rejection = (StatusCode, Json<serde_json::Value>);

/// Metadata about the incoming source revision, assembled by the import
/// handler before parsing/persistence.
pub(super) struct IncomingSource {
    pub id: String,
    pub name: String,
    pub bucket: String,
    pub path: String,
    pub version: SourceVersion,
    pub bytes_transferred: u64,
    pub elapsed_ms: u64,
    pub resolved_server_side: bool,
}

/// Bytes plus authoritative version resolved server-side from Drive.
pub(super) struct ResolvedSource {
    pub bytes: Vec<u8>,
    pub version: SourceVersion,
}

/// Distinguishes missing, inaccessible and temporary read failures so a
/// transient error is retryable and never treated as an absent source.
pub(super) fn import_storage_read_rejection(error: String) -> Rejection {
    match storage_failure_kind(&error) {
        StorageFailureKind::Missing => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "The presentation source was not found",
                "code": "source_not_found",
                "retryable": false
            })),
        ),
        StorageFailureKind::Inaccessible => (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "The presentation storage is inaccessible",
                "code": "storage_inaccessible",
                "retryable": false
            })),
        ),
        StorageFailureKind::Temporary => {
            log::warn!("slides import: storage read failed, refusing absence: {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(serde_json::json!({
                    "error": "Could not read the presentation. Your current deck was not changed — try again.",
                    "code": "deck_read_failed",
                    "retryable": true
                })),
            )
        }
    }
}

pub(super) fn source_conflict_rejection(conflict: SourceConflict) -> Rejection {
    let message = conflict.message.clone();
    let mut body = match serde_json::to_value(&conflict) {
        Ok(value) => value,
        Err(error) => {
            log::error!("slides import: conflict serialization failed: {error}");
            serde_json::json!({})
        }
    };
    if let Some(map) = body.as_object_mut() {
        map.insert("error".to_string(), serde_json::json!(message));
        map.insert("retryable".to_string(), serde_json::json!(false));
    }
    (StatusCode::CONFLICT, Json(body))
}

/// Resolve a Drive reference server-side with the same authorization and
/// admission route as an upload. The caller still passes the fetched bytes
/// through the shared size/macro/hostile/malware/admission gates.
pub(super) async fn resolve_source_from_drive<D: DriveOps>(
    state: &SlidesState<D>,
    owner_id: &str,
    bucket: &str,
    path: &str,
) -> Result<ResolvedSource, Rejection> {
    let bucket = bucket.trim();
    let path = path.trim();
    if bucket.is_empty() || path.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "A Drive bucket and path are required",
                "code": "source_identity_required",
                "retryable": false
            })),
        ));
    }
    let bot_bucket = state.conn.get().ok().map(|mut conn| {
        let (_bot_id, bot_name) = (state.get_default_bot)(&mut conn);
        botbasic_core::utils::bot_drive_location_for_name(&mut conn, &bot_name).bucket
    });
    if bot_bucket.as_deref() != Some(bucket) || !path_belongs_to_owner(path, owner_id) {
        log::warn!("slides import: refused server-side source {bucket}/{path} for {owner_id}");
        return Err((
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "The Drive source cannot be read for this import",
                "code": "source_not_writable",
                "retryable": false
            })),
        ));
    }
    let Some(drive) = state.drive.as_ref() else {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({
                "error": "The presentation source could not be read; storage is unavailable — try again.",
                "code": "slides_import_unavailable",
                "retryable": true
            })),
        ));
    };
    let stored = drive
        .get_object_versioned(bucket, path)
        .await
        .map_err(import_storage_read_rejection)?;
    let mut version = stored.version;
    if version.digest.is_none() {
        version.digest = Some(content_digest(&stored.bytes));
    }
    Ok(ResolvedSource {
        bytes: stored.bytes,
        version,
    })
}
