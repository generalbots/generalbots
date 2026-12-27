//! #4545 — Restore-from-archive operation with conflict refusal and integrity
//! verification.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use botlib::traits::DriveRepository;

use super::location::ensure_archivable_key;
use super::service::{
    audit_object_key, build_audit_event, build_restore_metadata, clean_optional, cleanup_keys,
    metadata_object_key, object_exists_safe, read_archive_metadata, sha256_hex, verify_copy,
    write_json_object, AuditDraft,
};
use super::types::*;

async fn rollback_active(
    drive: &dyn DriveRepository,
    input: &ArchiveRestoreInput,
    previous: Option<&[u8]>,
) {
    match previous {
        Some(bytes) => {
            if let Err(error) = drive
                .put_object(&input.active_bucket, &input.active_key, bytes.to_vec(), None)
                .await
            {
                log::warn!(
                    "drive gbarchive restore rollback failed for {}/{}: {error}",
                    input.active_bucket,
                    input.active_key
                );
            }
        }
        None => {
            if let Err(error) = drive
                .delete_object(&input.active_bucket, &input.active_key)
                .await
            {
                log::warn!(
                    "drive gbarchive restore cleanup failed for {}/{}: {error}",
                    input.active_bucket,
                    input.active_key
                );
            }
        }
    }
}

pub async fn restore_from_archive(
    drive: &dyn DriveRepository,
    input: &ArchiveRestoreInput,
    now: DateTime<Utc>,
) -> Result<ArchiveOperationOutcome, ArchiveError> {
    ensure_archivable_key(&input.active_key)?;
    ensure_archivable_key(&input.archive_key)?;
    if input.active_bucket == input.archive_bucket && input.active_key == input.archive_key {
        return Err(ArchiveError::BadRequest(
            "Source and archive location are identical".to_string(),
        ));
    }
    let archived_data = drive
        .get_object(&input.archive_bucket, &input.archive_key)
        .await
        .map_err(|error| {
            log::warn!(
                "drive gbarchive restore source read failed for {}/{}: {error}",
                input.archive_bucket,
                input.archive_key
            );
            ArchiveError::NotFound("Archived file was not found".to_string())
        })?;
    let size = archived_data.len() as u64;
    let checksum = sha256_hex(&archived_data);
    let archived_metadata =
        read_archive_metadata(drive, &input.archive_bucket, &input.archive_key).await?;
    if let Some(meta) = archived_metadata.as_ref() {
        if meta.checksum_sha256 != checksum || meta.size != size {
            return Err(ArchiveError::Conflict(
                "Archived file does not match its archive metadata".to_string(),
            ));
        }
    }
    let archive_meta = match drive
        .get_object_metadata(&input.archive_bucket, &input.archive_key)
        .await
    {
        Ok(meta) => meta,
        Err(error) => {
            log::warn!("drive gbarchive restore metadata failed: {error}");
            None
        }
    };
    let archive_etag = archive_meta
        .as_ref()
        .and_then(|meta| meta.etag.clone())
        .or_else(|| archived_metadata.as_ref().and_then(|meta| meta.etag.clone()));
    let active_exists = object_exists_safe(drive, &input.active_bucket, &input.active_key).await?;
    let mut metadata = match archived_metadata {
        Some(meta) => meta,
        None => build_restore_metadata(input, now, &checksum, archive_etag.clone(), size),
    };
    metadata.original_bucket = input.active_bucket.clone();
    metadata.original_key = input.active_key.clone();
    metadata.original_path = input.relative_path.clone();
    let metadata_key = metadata_object_key(&input.archive_key);
    if input.dry_run {
        return Ok(ArchiveOperationOutcome {
            metadata,
            audit: None,
            audit_id: None,
            audit_key: None,
            metadata_key: Some(metadata_key),
            dry_run: true,
            conflict: active_exists && !input.overwrite,
            etag: archive_etag,
        });
    }
    if active_exists && !input.overwrite {
        return Err(ArchiveError::Conflict(
            "An active file already exists at this path".to_string(),
        ));
    }
    let previous = if active_exists {
        match drive
            .get_object(&input.active_bucket, &input.active_key)
            .await
        {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                log::warn!(
                    "drive gbarchive restore previous copy read failed for {}/{}: {error}",
                    input.active_bucket,
                    input.active_key
                );
                None
            }
        }
    } else {
        None
    };
    drive
        .put_object(
            &input.active_bucket,
            &input.active_key,
            archived_data,
            None,
        )
        .await
        .map_err(|error| ArchiveError::Storage(format!("Restore write failed: {error}")))?;
    let restored = match drive
        .get_object(&input.active_bucket, &input.active_key)
        .await
    {
        Ok(bytes) => bytes,
        Err(error) => {
            rollback_active(drive, input, previous.as_deref()).await;
            return Err(ArchiveError::Storage(format!(
                "Restore verification read failed: {error}"
            )));
        }
    };
    let restored_meta = match drive
        .get_object_metadata(&input.active_bucket, &input.active_key)
        .await
    {
        Ok(meta) => meta,
        Err(error) => {
            log::warn!("drive gbarchive restored metadata failed: {error}");
            None
        }
    };
    if let Err(reason) = verify_copy(
        &checksum,
        size,
        archive_etag.as_deref(),
        &restored,
        restored_meta.as_ref(),
    ) {
        rollback_active(drive, input, previous.as_deref()).await;
        return Err(ArchiveError::Storage(format!(
            "Restore verification failed: {reason}"
        )));
    }
    let restored_etag = restored_meta
        .as_ref()
        .and_then(|meta| meta.etag.clone())
        .or_else(|| archive_etag.clone());
    let audit_id = Uuid::new_v4().to_string();
    let audit_key = audit_object_key(now, &audit_id);
    let audit = build_audit_event(AuditDraft {
        id: &audit_id,
        action: "restore-from-archive",
        outcome: "restored",
        actor: &input.actor,
        at: now,
        reason: clean_optional(input.reason.as_deref()),
        record_link: clean_optional(input.record_link.as_deref()),
        source_bucket: &input.archive_bucket,
        source_key: &input.archive_key,
        source_path: &input.relative_path,
        destination_bucket: &input.active_bucket,
        destination_key: &input.active_key,
        destination_path: &input.relative_path,
        checksum: &checksum,
        etag: restored_etag.clone(),
        size,
        detail: None,
    });
    if let Err(error) = write_json_object(drive, &input.archive_bucket, &audit_key, &audit).await {
        rollback_active(drive, input, previous.as_deref()).await;
        return Err(error);
    }
    if let Err(error) = drive
        .delete_object(&input.archive_bucket, &input.archive_key)
        .await
    {
        cleanup_keys(drive, &input.archive_bucket, &[audit_key]).await;
        rollback_active(drive, input, previous.as_deref()).await;
        return Err(ArchiveError::Storage(format!(
            "Archived copy could not be removed after restore: {error}"
        )));
    }
    if let Err(error) = drive
        .delete_object(&input.archive_bucket, &metadata_key)
        .await
    {
        log::warn!(
            "drive gbarchive restored metadata cleanup failed for {}/{}: {error}",
            input.archive_bucket,
            metadata_key
        );
    }
    metadata.etag = restored_etag.clone();
    Ok(ArchiveOperationOutcome {
        metadata,
        audit: Some(audit),
        audit_id: Some(audit_id),
        audit_key: Some(audit_key),
        metadata_key: Some(metadata_key),
        dry_run: false,
        conflict: false,
        etag: restored_etag,
    })
}
