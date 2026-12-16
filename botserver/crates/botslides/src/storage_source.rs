//! #4201 — authoritative source versions, digest, conditional writes and
//! missing/inaccessible/temporary storage failure classification.
//!
//! Kept as a submodule of `storage.rs` so the public `crate::storage::*` API
//! stays unchanged while the original storage file stays inside the size
//! limit.

use super::{get_presentation_pptx_path, get_user_presentations_path, DriveOps};
use crate::types::{SourceBinding, SourceVersion};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use tokio::sync::RwLock;
use uuid::Uuid;

type CacheEntry = (Vec<u8>, DateTime<Utc>);
type CacheMap = HashMap<String, CacheEntry>;

static PRESENTATION_CACHE: once_cell::sync::Lazy<RwLock<CacheMap>> =
    once_cell::sync::Lazy::new(|| RwLock::new(HashMap::new()));

const CACHE_TTL_SECS: i64 = 3600;

pub async fn cache_presentation_bytes(pres_id: &str, bytes: Vec<u8>) {
    let mut cache = PRESENTATION_CACHE.write().await;
    cache.insert(pres_id.to_string(), (bytes, Utc::now()));
    let now = Utc::now();
    cache.retain(|_, (_, modified)| (now - *modified).num_seconds() < CACHE_TTL_SECS);
}

pub async fn get_cached_presentation_bytes(pres_id: &str) -> Option<Vec<u8>> {
    let cache = PRESENTATION_CACHE.read().await;
    cache.get(pres_id).map(|(bytes, _)| bytes.clone())
}

/// An object read together with the storage version markers it exposed.
#[derive(Debug, Clone)]
pub struct StoredObject {
    pub bytes: Vec<u8>,
    pub version: SourceVersion,
}

/// Result of a conditional write that could not be applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionalWriteError {
    /// The object no longer matches the version the editor opened.
    Conflict { current: SourceVersion },
    /// The backend cannot guarantee an atomic conditional write.
    Unsupported,
    /// The caller had no known expected version to condition on.
    MissingPrecondition,
    /// The storage operation failed for another reason.
    Failed(String),
}

/// Classified storage error kind so callers never turn an inaccessible or
/// transient failure into "absent".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageFailureKind {
    Missing,
    Inaccessible,
    Temporary,
}

/// Server-computed content digest. UUID v5 uses SHA-1 over the namespace +
/// bytes and is available without adding a dependency to this crate; it is a
/// stable content identity, while ETag/version remain the authoritative
/// backend markers when an adapter exposes them.
pub fn content_digest(bytes: &[u8]) -> String {
    let digest = Uuid::new_v5(&Uuid::NAMESPACE_URL, bytes)
        .simple()
        .to_string();
    format!("v5:{digest}")
}

pub fn storage_failure_kind(error: &str) -> StorageFailureKind {
    let lower = error.to_ascii_lowercase();
    if lower.contains("404")
        || lower.contains("not found")
        || lower.contains("notfound")
        || lower.contains("nosuchkey")
        || lower.contains("no such key")
        || lower.contains("nosuchobject")
        || lower.contains("no such object")
        || lower.contains("no such file")
    {
        return StorageFailureKind::Missing;
    }
    if lower.contains("403")
        || lower.contains("access denied")
        || lower.contains("accessdenied")
        || lower.contains("forbidden")
        || lower.contains("unauthorized")
        || lower.contains("invalidaccesskey")
        || lower.contains("invalid access key")
        || lower.contains("signaturedoesnotmatch")
        || lower.contains("permission denied")
        || lower.contains("inaccessible")
    {
        return StorageFailureKind::Inaccessible;
    }
    StorageFailureKind::Temporary
}

/// True when both versions expose at least one authoritative field that can be
/// compared. Without a shared field a preflight read cannot prove a mismatch.
fn versions_comparable(expected: &SourceVersion, current: &SourceVersion) -> bool {
    (expected.digest.is_some() && current.digest.is_some())
        || (expected.version.is_some() && current.version.is_some())
        || (expected.etag.is_some() && current.etag.is_some())
}

pub fn is_not_found_error(error: &str) -> bool {
    storage_failure_kind(error) == StorageFailureKind::Missing
}

/// Sidecar object holding a deck's source binding. It is separate from the
/// deck JSON so every model-only save handler preserves the source metadata.
pub fn get_presentation_source_path(user_id: &str, presentation_id: &str) -> String {
    format!(
        "{}/{}.source.json",
        get_user_presentations_path(user_id),
        presentation_id
    )
}

pub async fn load_source_binding<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation_id: &str,
) -> Result<Option<SourceBinding>, String> {
    let path = get_presentation_source_path(user_id, presentation_id);
    let stored = match drive.get_object_versioned("gbo", &path).await {
        Ok(stored) => stored,
        Err(error) if is_not_found_error(&error) => return Ok(None),
        Err(error) => return Err(error),
    };
    serde_json::from_slice::<SourceBinding>(&stored.bytes)
        .map(Some)
        .map_err(|error| format!("invalid source binding for {presentation_id}: {error}"))
}

pub async fn save_source_binding<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation_id: &str,
    binding: &SourceBinding,
) -> Result<(), String> {
    let path = get_presentation_source_path(user_id, presentation_id);
    let body = serde_json::to_vec_pretty(binding)
        .map_err(|error| format!("source binding serialization error: {error}"))?;
    drive
        .put_object("gbo", &path, body, "application/json")
        .await
}

/// Checked package read: only a real not-found is `Ok(None)`. An inaccessible
/// or temporary read failure is an error and must not be treated as absence.
pub async fn load_presentation_pptx_checked<D: DriveOps>(
    drive: &D,
    user_id: &str,
    presentation_id: &str,
) -> Result<Option<Vec<u8>>, String> {
    let path = get_presentation_pptx_path(user_id, presentation_id);
    match drive.get_object("gbo", &path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if is_not_found_error(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Conditional write-back of the package the user is editing (#2041, #3268,
/// #4201). `expected` is the version the editor opened; `None` means
/// create-only (the object must not exist yet). Links bound to the target are
/// revoked before the replace (GHSA-7g4m-qrx4-c49j), and a rejected
/// precondition leaves the newer object untouched.
pub async fn write_source_object<D: DriveOps>(
    drive: &D,
    bucket: &str,
    key: &str,
    bytes: Vec<u8>,
    expected: Option<&SourceVersion>,
    revoke: impl Fn(&str, &str) -> Result<(), String>,
) -> Result<SourceVersion, ConditionalWriteError> {
    if let Some(expected) = expected {
        if !expected.is_known() {
            return Err(ConditionalWriteError::MissingPrecondition);
        }
    }
    // Preflight the current object before revoking its public links: a stale
    // or create-only conflict must not strip the sharing of an object this
    // save is not replacing.
    match drive.get_object_versioned(bucket, key).await {
        Ok(current) => {
            let conflict = match expected {
                None => true,
                Some(expected) => {
                    versions_comparable(expected, &current.version)
                        && !expected.matches(&current.version)
                }
            };
            if conflict {
                return Err(ConditionalWriteError::Conflict {
                    current: current.version,
                });
            }
        }
        Err(error) if is_not_found_error(&error) => {
            if expected.is_some() {
                return Err(ConditionalWriteError::Conflict {
                    current: SourceVersion::default(),
                });
            }
        }
        Err(error) => return Err(ConditionalWriteError::Failed(error)),
    }
    revoke(bucket, key).map_err(ConditionalWriteError::Failed)?;
    drive
        .put_object_if_match(
            bucket,
            key,
            bytes,
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            expected,
        )
        .await
}
