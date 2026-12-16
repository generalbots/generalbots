//! Where a save-back writes, and whether it may (#3268).
//!
//! `source_bucket`/`source_path` are recorded when a file is opened, so they
//! are request data and carry no authority: the repository uses instance
//! credentials, and a stale working copy from another tenant would otherwise
//! overwrite that tenant's object. The destination is therefore decided (and
//! re-authorised) on every save:
//!
//! * a preserved package is written back to the object the user opened
//!   (`in_place: true`), like Docs (#3267) and Sheets (#3272);
//! * a regenerated package never replaces the original — it goes to the
//!   `{stem}.gbslides.pptx` sibling;
//! * a bucket that is not the bot's Drive bucket, or a path in another member's
//!   namespace, is refused with the typed code `source_not_writable`.

use crate::storage::{
    content_digest, storage_failure_kind, write_source_object, ConditionalWriteError, DriveOps,
    StorageFailureKind, PRESENTATION_NOT_FOUND,
};
use crate::types::{
    SaveTargetInfo, SourceBinding, SourceConflict, SourceVersion, SOURCE_VERSION_CONFLICT,
};
use axum::http::StatusCode;
use axum::Json;
use botdrive::tenant_access::path_belongs_to_owner;
use uuid::Uuid;

/// Machine code for a destination the caller may not write.
pub const SOURCE_NOT_WRITABLE: &str = "source_not_writable";

/// #3734/#4201 — read rejection for save/rename: missing stays 404,
/// inaccessible is a distinct non-retryable 403, and a temporary failure stays
/// a retryable 503 so an edited deck is never replaced by a blank one.
pub fn save_read_rejection(error: String) -> (StatusCode, Json<serde_json::Value>) {
    if error == PRESENTATION_NOT_FOUND {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": error })),
        );
    }
    match storage_failure_kind(&error) {
        StorageFailureKind::Inaccessible => (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({
                "error": "The presentation storage is inaccessible",
                "code": "storage_inaccessible",
                "retryable": false
            })),
        ),
        StorageFailureKind::Missing => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": PRESENTATION_NOT_FOUND })),
        ),
        StorageFailureKind::Temporary => {
            log::warn!("slides save: deck read failed, refusing to treat it as missing: {error}");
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

/// `409 stale_revision` when a client save was built against an older model
/// revision than the stored deck (#4201).
pub fn stale_revision_rejection(
    expected: u64,
    current: u64,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "stale revision: the deck changed after this save was created",
            "code": "stale_revision",
            "revision": expected,
            "current_revision": current,
            "retryable": false
        })),
    )
}

/// Result of a conditional source write-back.
#[derive(Debug, Clone)]
pub struct SourceWriteOutcome {
    pub target: SaveTargetInfo,
    pub version: SourceVersion,
    pub in_place: bool,
    /// True when the opened object could not be conditionally replaced and a
    /// unique safe copy was written instead.
    pub used_unique_copy: bool,
}

/// Refusal/failure of a source write-back, with the conflict details for the
/// client and whether retrying is meaningful.
#[derive(Debug, Clone)]
pub struct SourceWriteError {
    pub code: &'static str,
    pub detail: String,
    pub conflict: Option<SourceConflict>,
    pub retryable: bool,
}

impl SourceWriteError {
    fn failed(detail: String) -> Self {
        let retryable = storage_failure_kind(&detail) == StorageFailureKind::Temporary;
        Self {
            code: if retryable {
                "source_write_retry"
            } else {
                "write_failed"
            },
            detail,
            conflict: None,
            retryable,
        }
    }
}

/// The key a save-back writes and whether it is the opened object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveDestination {
    pub key: String,
    pub in_place: bool,
}

/// `dir/sample.pptx` → `dir/sample.gbslides.pptx`; a path without an extension
/// gets `.gbslides.pptx` appended. Save-back never overwrites the source with a
/// rebuilt deck.
pub fn sibling_pptx_path(path: &str) -> String {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
    format!("{dir}{stem}.gbslides.pptx")
}

/// The destination of a save-back, or the typed code that refuses one.
pub fn destination(
    source_bucket: &str,
    source_path: &str,
    owner_id: &str,
    bot_bucket: Option<&str>,
    preserved: bool,
) -> Result<SaveDestination, &'static str> {
    let bucket = source_bucket.trim();
    if bucket.is_empty() || bot_bucket != Some(bucket) {
        log::warn!("slides save-back: refused bucket '{source_bucket}' for owner {owner_id}");
        return Err(SOURCE_NOT_WRITABLE);
    }
    let path = source_path.trim();
    if path.is_empty() || !path_belongs_to_owner(path, owner_id) {
        log::warn!("slides save-back: denied source path '{path}' for owner {owner_id}");
        return Err(SOURCE_NOT_WRITABLE);
    }
    if preserved {
        return Ok(SaveDestination {
            key: path.to_string(),
            in_place: true,
        });
    }
    Ok(SaveDestination {
        key: sibling_pptx_path(path),
        in_place: false,
    })
}

/// `dir/deck.pptx` → `dir/deck.gbslides-{suffix}.pptx`: a copy that cannot
/// collide with an existing object, used when a backend cannot guarantee a
/// conditional write or when the sibling itself changed underneath the save.
pub fn unique_copy_path(path: &str) -> String {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
    let suffix = Uuid::new_v4().simple().to_string();
    let short: String = suffix.chars().take(8).collect();
    format!("{dir}{stem}.gbslides-{short}.pptx")
}

/// Writes the exported package with an atomic conditional check against the
/// opened version (#4201). A genuine version conflict refuses without touching
/// the newer object; a backend that cannot guarantee the conditional write (or
/// a sibling that already changed) falls back to a unique safe copy.
pub async fn write_source_back<D: DriveOps>(
    drive: &D,
    source_bucket: &str,
    source_path: &str,
    owner_id: &str,
    presentation_id: &str,
    bot_bucket: Option<&str>,
    preserved: bool,
    bytes: Vec<u8>,
    binding: &mut Option<SourceBinding>,
    revoke: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<SourceWriteOutcome, SourceWriteError> {
    let destination =
        destination(source_bucket, source_path, owner_id, bot_bucket, preserved).map_err(
            |code| SourceWriteError {
                code,
                detail: "the opened object cannot be re-authorised for this save".to_string(),
                conflict: None,
                retryable: false,
            },
        )?;
    let content_type =
        "application/vnd.openxmlformats-officedocument.presentationml.presentation";

    if destination.in_place {
        let expected = binding
            .as_ref()
            .map(SourceBinding::source_version)
            .filter(SourceVersion::is_known);
        if let Some(expected) = expected {
            match write_source_object(
                drive,
                source_bucket,
                &destination.key,
                bytes.clone(),
                Some(&expected),
                &revoke,
            )
            .await
            {
                Ok(version) => {
                    if let Some(binding) = binding.as_mut() {
                        binding.apply_source_version(&version);
                    }
                    return Ok(SourceWriteOutcome {
                        target: SaveTargetInfo {
                            bucket: source_bucket.to_string(),
                            path: destination.key,
                            in_place: true,
                        },
                        version,
                        in_place: true,
                        used_unique_copy: false,
                    });
                }
                Err(ConditionalWriteError::Conflict { current }) => {
                    return Err(SourceWriteError {
                        code: SOURCE_VERSION_CONFLICT,
                        detail: "the Drive file changed after it was opened".to_string(),
                        conflict: Some(SourceConflict::for_save_conflict(
                            presentation_id,
                            source_bucket,
                            &destination.key,
                            &expected,
                            &current,
                            binding.as_ref().and_then(|b| b.model_revision),
                        )),
                        retryable: false,
                    });
                }
                Err(ConditionalWriteError::Unsupported)
                | Err(ConditionalWriteError::MissingPrecondition) => {}
                Err(ConditionalWriteError::Failed(detail)) => {
                    return Err(SourceWriteError::failed(detail));
                }
            }
        }
        // The opened version cannot be guaranteed: write a unique copy rather
        // than risking a stale in-place overwrite.
        return write_unique_copy(
            drive,
            source_bucket,
            source_path,
            presentation_id,
            content_type,
            bytes,
            binding,
            &revoke,
        )
        .await;
    }

    let expected = binding
        .as_ref()
        .filter(|b| b.sibling_path.as_deref() == Some(destination.key.as_str()))
        .map(SourceBinding::sibling_version)
        .filter(SourceVersion::is_known);
    match write_source_object(
        drive,
        source_bucket,
        &destination.key,
        bytes.clone(),
        expected.as_ref(),
        &revoke,
    )
    .await
    {
        Ok(version) => {
            if let Some(binding) = binding.as_mut() {
                binding.sibling_path = Some(destination.key.clone());
                binding.apply_sibling_version(&version);
            }
            Ok(SourceWriteOutcome {
                target: SaveTargetInfo {
                    bucket: source_bucket.to_string(),
                    path: destination.key,
                    in_place: false,
                },
                version,
                in_place: false,
                used_unique_copy: false,
            })
        }
        Err(ConditionalWriteError::Conflict { current }) => {
            let expected_version = expected.clone().unwrap_or_default();
            Err(SourceWriteError {
                code: SOURCE_VERSION_CONFLICT,
                detail: "the sibling Drive copy changed after it was written".to_string(),
                conflict: Some(SourceConflict::for_save_conflict(
                    presentation_id,
                    source_bucket,
                    &destination.key,
                    &expected_version,
                    &current,
                    binding.as_ref().and_then(|b| b.model_revision),
                )),
                retryable: false,
            })
        }
        Err(ConditionalWriteError::Unsupported)
        | Err(ConditionalWriteError::MissingPrecondition) => {
            write_unique_copy(
                drive,
                source_bucket,
                source_path,
                presentation_id,
                content_type,
                bytes,
                binding,
                &revoke,
            )
            .await
        }
        Err(ConditionalWriteError::Failed(detail)) => Err(SourceWriteError::failed(detail)),
    }
}

async fn write_unique_copy<D: DriveOps>(
    drive: &D,
    source_bucket: &str,
    source_path: &str,
    presentation_id: &str,
    content_type: &str,
    bytes: Vec<u8>,
    binding: &mut Option<SourceBinding>,
    revoke: &impl Fn(&str, &str) -> Result<(), String>,
) -> Result<SourceWriteOutcome, SourceWriteError> {
    let key = unique_copy_path(source_path);
    revoke(source_bucket, &key).map_err(SourceWriteError::failed)?;
    drive
        .put_object(source_bucket, &key, bytes.clone(), content_type)
        .await
        .map_err(SourceWriteError::failed)?;
    let version = SourceVersion {
        version: None,
        etag: None,
        digest: Some(content_digest(&bytes)),
    };
    if let Some(binding) = binding.as_mut() {
        binding.sibling_path = Some(key.clone());
        binding.apply_sibling_version(&version);
    }
    log::warn!(
        "slides save-back: wrote unique copy {key} for {presentation_id} instead of replacing the opened object"
    );
    Ok(SourceWriteOutcome {
        target: SaveTargetInfo {
            bucket: source_bucket.to_string(),
            path: key,
            in_place: false,
        },
        version,
        in_place: false,
        used_unique_copy: true,
    })
}


#[cfg(test)]
#[path = "save_target_tests.rs"]
mod save_target_tests;

#[cfg(test)]
#[path = "save_conditional_tests.rs"]
mod save_conditional_tests;
