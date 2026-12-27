//! #4545 — Shared storage helpers, checksum verification and metadata/audit
//! record builders for the mirrored archive bucket.

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use botlib::traits::{DriveObjectMetadata, DriveRepository};

use super::types::*;

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

pub(crate) fn metadata_object_key(archive_key: &str) -> String {
    format!(
        "{ARCHIVE_METADATA_PREFIX}{}.json",
        sha256_hex(archive_key.as_bytes())
    )
}

pub(crate) fn audit_object_key(now: DateTime<Utc>, id: &str) -> String {
    format!(
        "{ARCHIVE_AUDIT_PREFIX}{}-{id}.json",
        now.format("%Y%m%dT%H%M%S%3fZ")
    )
}

pub(crate) fn clean_optional(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

pub(crate) fn is_missing_bucket_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    lower.contains("nosuchbucket")
        || lower.contains("no such bucket")
        || lower.contains("bucket not found")
        || lower.contains("buckets not found")
}

pub(crate) fn is_missing_object_error(error: &str) -> bool {
    let lower = error.to_ascii_lowercase();
    is_missing_bucket_error(&lower)
        || lower.contains("nosuchkey")
        || lower.contains("no such key")
        || lower.contains("not found")
        || lower.contains("missing object")
}

pub(crate) async fn object_exists_safe(
    drive: &dyn DriveRepository,
    bucket: &str,
    key: &str,
) -> Result<bool, ArchiveError> {
    match drive.object_exists(bucket, key).await {
        Ok(found) => Ok(found),
        Err(error) if is_missing_object_error(&error) => Ok(false),
        Err(error) => Err(ArchiveError::Storage(format!(
            "Object lookup failed for {bucket}/{key}: {error}"
        ))),
    }
}

pub(crate) async fn ensure_archive_bucket(
    drive: &dyn DriveRepository,
    bucket: &str,
) -> Result<(), ArchiveError> {
    drive
        .create_bucket_if_not_exists(bucket)
        .await
        .map_err(|error| {
            ArchiveError::Storage(format!("Archive bucket '{bucket}' could not be created: {error}"))
        })
}

pub(crate) async fn cleanup_keys(drive: &dyn DriveRepository, bucket: &str, keys: &[String]) {
    for key in keys {
        if let Err(error) = drive.delete_object(bucket, key).await {
            log::warn!("drive gbarchive cleanup failed for {bucket}/{key}: {error}");
        }
    }
}

fn normalize_etag(value: &str) -> String {
    value
        .trim()
        .trim_matches('"')
        .trim()
        .to_ascii_lowercase()
}

fn etags_conflict(source: Option<&str>, destination: Option<&str>) -> bool {
    match (source, destination) {
        (Some(source), Some(destination)) => {
            let source = normalize_etag(source);
            let destination = normalize_etag(destination);
            !source.is_empty()
                && !destination.is_empty()
                && !source.contains('-')
                && !destination.contains('-')
                && source != destination
        }
        _ => false,
    }
}

pub(crate) fn verify_copy(
    expected_checksum: &str,
    expected_size: u64,
    expected_etag: Option<&str>,
    stored: &[u8],
    stored_meta: Option<&DriveObjectMetadata>,
) -> Result<(), &'static str> {
    if stored.len() as u64 != expected_size {
        return Err("size mismatch");
    }
    if sha256_hex(stored) != expected_checksum {
        return Err("checksum mismatch");
    }
    if let Some(meta) = stored_meta {
        if meta.size != expected_size {
            return Err("metadata size mismatch");
        }
        if etags_conflict(expected_etag, meta.etag.as_deref()) {
            return Err("ETag mismatch");
        }
    }
    Ok(())
}

pub(crate) fn build_metadata(
    input: &ArchiveMoveInput,
    now: DateTime<Utc>,
    checksum: &str,
    etag: Option<String>,
    size: u64,
) -> ArchiveMetadata {
    ArchiveMetadata {
        schema: ARCHIVE_METADATA_SCHEMA.to_string(),
        archive_bucket: input.archive_bucket.clone(),
        archive_key: input.archive_key.clone(),
        original_bucket: input.active_bucket.clone(),
        original_key: input.active_key.clone(),
        original_path: input.relative_path.clone(),
        archived_by: input.actor.label(),
        archived_at: format_timestamp(now),
        reason: clean_optional(input.reason.as_deref()),
        record_link: clean_optional(input.record_link.as_deref()),
        checksum_sha256: checksum.to_string(),
        etag,
        size,
        retention_until: clean_optional(input.retention_until.as_deref()),
    }
}

pub(crate) fn build_restore_metadata(
    input: &ArchiveRestoreInput,
    now: DateTime<Utc>,
    checksum: &str,
    etag: Option<String>,
    size: u64,
) -> ArchiveMetadata {
    ArchiveMetadata {
        schema: ARCHIVE_METADATA_SCHEMA.to_string(),
        archive_bucket: input.archive_bucket.clone(),
        archive_key: input.archive_key.clone(),
        original_bucket: input.active_bucket.clone(),
        original_key: input.active_key.clone(),
        original_path: input.relative_path.clone(),
        archived_by: input.actor.label(),
        archived_at: format_timestamp(now),
        reason: clean_optional(input.reason.as_deref()),
        record_link: clean_optional(input.record_link.as_deref()),
        checksum_sha256: checksum.to_string(),
        etag,
        size,
        retention_until: None,
    }
}

pub(crate) struct AuditDraft<'a> {
    pub id: &'a str,
    pub action: &'a str,
    pub outcome: &'a str,
    pub actor: &'a ArchiveActor,
    pub at: DateTime<Utc>,
    pub reason: Option<String>,
    pub record_link: Option<String>,
    pub source_bucket: &'a str,
    pub source_key: &'a str,
    pub source_path: &'a str,
    pub destination_bucket: &'a str,
    pub destination_key: &'a str,
    pub destination_path: &'a str,
    pub checksum: &'a str,
    pub etag: Option<String>,
    pub size: u64,
    pub detail: Option<String>,
}

pub(crate) fn build_audit_event(draft: AuditDraft<'_>) -> ArchiveAuditEvent {
    ArchiveAuditEvent {
        schema: ARCHIVE_AUDIT_SCHEMA.to_string(),
        id: draft.id.to_string(),
        action: draft.action.to_string(),
        outcome: draft.outcome.to_string(),
        actor_id: draft.actor.id.clone(),
        actor_email: draft.actor.email.clone(),
        at: format_timestamp(draft.at),
        reason: draft.reason,
        record_link: draft.record_link,
        source_bucket: draft.source_bucket.to_string(),
        source_key: draft.source_key.to_string(),
        source_path: draft.source_path.to_string(),
        destination_bucket: draft.destination_bucket.to_string(),
        destination_key: draft.destination_key.to_string(),
        destination_path: draft.destination_path.to_string(),
        checksum_sha256: draft.checksum.to_string(),
        etag: draft.etag,
        size: draft.size,
        detail: draft.detail,
    }
}

pub(crate) async fn write_json_object<T: serde::Serialize>(
    drive: &dyn DriveRepository,
    bucket: &str,
    key: &str,
    value: &T,
) -> Result<(), ArchiveError> {
    let bytes = serde_json::to_vec(value)
        .map_err(|error| ArchiveError::Storage(format!("JSON serialization failed: {error}")))?;
    drive
        .put_object(bucket, key, bytes, Some("application/json"))
        .await
        .map_err(|error| ArchiveError::Storage(format!("Write failed for {bucket}/{key}: {error}")))
}

pub async fn read_archive_metadata(
    drive: &dyn DriveRepository,
    archive_bucket: &str,
    archive_key: &str,
) -> Result<Option<ArchiveMetadata>, ArchiveError> {
    let key = metadata_object_key(archive_key);
    match drive.get_object(archive_bucket, &key).await {
        Ok(bytes) => serde_json::from_slice::<ArchiveMetadata>(&bytes)
            .map(Some)
            .map_err(|error| {
                ArchiveError::Storage(format!("Archive metadata is unreadable: {error}"))
            }),
        Err(error) if is_missing_object_error(&error) => Ok(None),
        Err(error) => Err(ArchiveError::Storage(format!(
            "Archive metadata read failed for {archive_bucket}/{key}: {error}"
        ))),
    }
}
