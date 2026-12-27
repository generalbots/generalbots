//! #4545 — Move-to-archive operation with checksum/ETag verification.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use botlib::traits::DriveRepository;

use super::location::ensure_archivable_key;
use super::service::{
    audit_object_key, build_audit_event, build_metadata, cleanup_keys, ensure_archive_bucket,
    metadata_object_key, object_exists_safe, sha256_hex, verify_copy, write_json_object, AuditDraft,
};
use super::types::*;

pub async fn move_to_archive(
    drive: &dyn DriveRepository,
    input: &ArchiveMoveInput,
    now: DateTime<Utc>,
) -> Result<ArchiveOperationOutcome, ArchiveError> {
    ensure_archivable_key(&input.active_key)?;
    ensure_archivable_key(&input.archive_key)?;
    if input.active_bucket == input.archive_bucket && input.active_key == input.archive_key {
        return Err(ArchiveError::BadRequest(
            "Source and archive location are identical".to_string(),
        ));
    }
    let source_meta = match drive
        .get_object_metadata(&input.active_bucket, &input.active_key)
        .await
    {
        Ok(meta) => meta,
        Err(error) => {
            log::warn!(
                "drive gbarchive source metadata failed for {}/{}: {error}",
                input.active_bucket,
                input.active_key
            );
            None
        }
    };
    let source_data = drive
        .get_object(&input.active_bucket, &input.active_key)
        .await
        .map_err(|error| {
            log::warn!(
                "drive gbarchive source read failed for {}/{}: {error}",
                input.active_bucket,
                input.active_key
            );
            ArchiveError::NotFound("Source file was not found in Drive".to_string())
        })?;
    let size = source_data.len() as u64;
    let checksum = sha256_hex(&source_data);
    let source_etag = source_meta.as_ref().and_then(|meta| meta.etag.clone());
    let content_type = source_meta
        .as_ref()
        .and_then(|meta| meta.content_type.clone());
    let archive_exists =
        object_exists_safe(drive, &input.archive_bucket, &input.archive_key).await?;
    let mut metadata = build_metadata(input, now, &checksum, source_etag.clone(), size);
    let planned_metadata_key = metadata_object_key(&input.archive_key);
    if input.dry_run {
        return Ok(ArchiveOperationOutcome {
            metadata,
            audit: None,
            audit_id: None,
            audit_key: None,
            metadata_key: Some(planned_metadata_key),
            dry_run: true,
            conflict: archive_exists,
            etag: source_etag,
        });
    }
    if archive_exists {
        return Err(ArchiveError::Conflict(
            "An archived file already exists at this path".to_string(),
        ));
    }
    ensure_archive_bucket(drive, &input.archive_bucket).await?;
    drive
        .put_object(
            &input.archive_bucket,
            &input.archive_key,
            source_data,
            content_type.as_deref(),
        )
        .await
        .map_err(|error| ArchiveError::Storage(format!("Archive write failed: {error}")))?;
    let stored = match drive
        .get_object(&input.archive_bucket, &input.archive_key)
        .await
    {
        Ok(bytes) => bytes,
        Err(error) => {
            cleanup_keys(drive, &input.archive_bucket, &[input.archive_key.clone()]).await;
            return Err(ArchiveError::Storage(format!(
                "Archive verification read failed: {error}"
            )));
        }
    };
    let stored_meta = match drive
        .get_object_metadata(&input.archive_bucket, &input.archive_key)
        .await
    {
        Ok(meta) => meta,
        Err(error) => {
            log::warn!("drive gbarchive archive metadata failed: {error}");
            None
        }
    };
    if let Err(reason) = verify_copy(
        &checksum,
        size,
        source_etag.as_deref(),
        &stored,
        stored_meta.as_ref(),
    ) {
        cleanup_keys(drive, &input.archive_bucket, &[input.archive_key.clone()]).await;
        return Err(ArchiveError::Storage(format!(
            "Archive copy verification failed: {reason}"
        )));
    }
    let archive_etag = stored_meta
        .as_ref()
        .and_then(|meta| meta.etag.clone())
        .or_else(|| source_etag.clone());
    metadata.etag = archive_etag.clone();
    if let Err(error) =
        write_json_object(drive, &input.archive_bucket, &planned_metadata_key, &metadata).await
    {
        cleanup_keys(drive, &input.archive_bucket, &[input.archive_key.clone()]).await;
        return Err(error);
    }
    let audit_id = Uuid::new_v4().to_string();
    let audit_key = audit_object_key(now, &audit_id);
    let audit = build_audit_event(AuditDraft {
        id: &audit_id,
        action: "move-to-archive",
        outcome: "archived",
        actor: &input.actor,
        at: now,
        reason: super::service::clean_optional(input.reason.as_deref()),
        record_link: super::service::clean_optional(input.record_link.as_deref()),
        source_bucket: &input.active_bucket,
        source_key: &input.active_key,
        source_path: &input.relative_path,
        destination_bucket: &input.archive_bucket,
        destination_key: &input.archive_key,
        destination_path: &input.relative_path,
        checksum: &checksum,
        etag: archive_etag.clone(),
        size,
        detail: None,
    });
    if let Err(error) = write_json_object(drive, &input.archive_bucket, &audit_key, &audit).await {
        cleanup_keys(
            drive,
            &input.archive_bucket,
            &[input.archive_key.clone(), planned_metadata_key.clone()],
        )
        .await;
        return Err(error);
    }
    if let Err(error) = drive
        .delete_object(&input.active_bucket, &input.active_key)
        .await
    {
        cleanup_keys(
            drive,
            &input.archive_bucket,
            &[
                input.archive_key.clone(),
                planned_metadata_key.clone(),
                audit_key.clone(),
            ],
        )
        .await;
        return Err(ArchiveError::Storage(format!(
            "Source could not be removed after archiving: {error}"
        )));
    }
    Ok(ArchiveOperationOutcome {
        metadata,
        audit: Some(audit),
        audit_id: Some(audit_id),
        audit_key: Some(audit_key),
        metadata_key: Some(planned_metadata_key),
        dry_run: false,
        conflict: false,
        etag: archive_etag,
    })
}
