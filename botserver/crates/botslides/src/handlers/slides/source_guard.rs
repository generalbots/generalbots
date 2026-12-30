//! Drive source-version guard for model mutations (#4186).
//!
//! A deck imported from Drive keeps a source binding with the version it was
//! opened from. Canvas edits and other model mutations must refuse to update a
//! stale working copy when that source object was replaced externally, so the
//! client can surface the conflict instead of silently overwriting or claiming
//! the edit was persisted. Decks without a Drive source or version binding
//! keep their local-only behavior.

use crate::storage::{
    content_digest, is_not_found_error, load_source_binding, storage_failure_kind, DriveOps,
    StorageFailureKind,
};
use crate::types::{
    presentation_revision, Presentation, SourceConflict, SourceVersion, SOURCE_VERSION_CONFLICT,
};
use crate::SlidesState;
use axum::http::StatusCode;
use axum::Json;
use serde_json::{json, Value};

type Rejection = (StatusCode, Json<Value>);

fn conflict_rejection(conflict: SourceConflict) -> Rejection {
    let message = conflict.message.clone();
    let mut conflict_value = serde_json::to_value(&conflict).unwrap_or_else(|_| {
        json!({
            "code": SOURCE_VERSION_CONFLICT,
            "message": message,
        })
    });
    if let Some(map) = conflict_value.as_object_mut() {
        if map
            .get("code")
            .and_then(Value::as_str)
            .is_none_or(|code| code.is_empty())
        {
            map.insert("code".to_string(), json!(SOURCE_VERSION_CONFLICT));
        }
    }
    let mut body = conflict_value.clone();
    if let Some(map) = body.as_object_mut() {
        map.insert("error".to_string(), json!(message));
        map.insert("success".to_string(), json!(false));
        map.insert("save".to_string(), json!("not-saved"));
        map.insert("retryable".to_string(), json!(false));
        map.insert("conflict".to_string(), conflict_value);
    }
    (StatusCode::CONFLICT, Json(body))
}

fn source_read_rejection(error: &str) -> Rejection {
    match storage_failure_kind(error) {
        StorageFailureKind::Inaccessible => (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "The presentation storage is inaccessible",
                "code": "storage_inaccessible",
                "retryable": false,
                "success": false,
                "save": "not-saved"
            })),
        ),
        StorageFailureKind::Missing => (
            StatusCode::CONFLICT,
            Json(json!({
                "error": "The Drive source changed after it was opened",
                "code": SOURCE_VERSION_CONFLICT,
                "retryable": false,
                "success": false,
                "save": "not-saved"
            })),
        ),
        StorageFailureKind::Temporary => (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({
                "error": "Could not verify the presentation source. Your edits were not applied — try again.",
                "code": "source_read_failed",
                "retryable": true,
                "success": false,
                "save": "not-saved"
            })),
        ),
    }
}

/// Refuses a model mutation when the deck's Drive source object no longer
/// matches the version recorded in its source binding.
pub(crate) async fn guard_source_version<D: DriveOps>(
    state: &SlidesState<D>,
    owner_id: &str,
    presentation: &Presentation,
) -> Result<(), Rejection> {
    let Some(drive) = state.drive.as_ref() else {
        return Ok(());
    };
    let binding = match load_source_binding(drive, owner_id, &presentation.id).await {
        Ok(Some(binding)) => binding,
        Ok(None) => return Ok(()),
        Err(error) => return Err(source_read_rejection(&error)),
    };
    let bucket = binding.bucket.trim();
    let path = binding.path.trim();
    if bucket.is_empty() || path.is_empty() {
        return Ok(());
    }
    let expected = binding.source_version();
    if !expected.is_known() {
        return Ok(());
    }
    let current = match drive.get_object_versioned(bucket, path).await {
        Ok(stored) => {
            let mut version = stored.version;
            if version.digest.is_none() {
                version.digest = Some(content_digest(&stored.bytes));
            }
            version
        }
        Err(error) if is_not_found_error(&error) => {
            let mut conflict = SourceConflict::for_save_conflict(
                &presentation.id,
                bucket,
                path,
                &expected,
                &SourceVersion::default(),
                Some(presentation_revision(presentation)),
            );
            conflict.baseline_revision = binding.baseline_revision;
            conflict.pending_edits = true;
            return Err(conflict_rejection(conflict));
        }
        Err(error) => return Err(source_read_rejection(&error)),
    };
    if !expected.differs_from(&current) {
        return Ok(());
    }
    let mut conflict = SourceConflict::for_save_conflict(
        &presentation.id,
        bucket,
        path,
        &expected,
        &current,
        Some(presentation_revision(presentation)),
    );
    conflict.baseline_revision = binding.baseline_revision;
    conflict.pending_edits = true;
    Err(conflict_rejection(conflict))
}
