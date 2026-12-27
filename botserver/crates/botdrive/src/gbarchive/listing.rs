//! #4545 — Paginated archive listing and audit trail reads.

use botlib::traits::DriveRepository;

use super::service::{is_missing_bucket_error, read_archive_metadata};
use super::types::*;

pub async fn list_archive_objects(
    drive: &dyn DriveRepository,
    archive_bucket: &str,
    active_prefix: &str,
    folder_filter: Option<&str>,
    query: Option<&str>,
    page: u32,
    page_size: u32,
) -> Result<ArchiveListData, ArchiveError> {
    let objects = match drive
        .list_objects_with_metadata(archive_bucket, Some(active_prefix))
        .await
    {
        Ok(objects) => objects,
        Err(error) if is_missing_bucket_error(&error) => Vec::new(),
        Err(error) => {
            return Err(ArchiveError::Storage(format!(
                "Archive listing failed for {archive_bucket}: {error}"
            )));
        }
    };
    let prefix = active_prefix.trim_start_matches('/');
    let filter = folder_filter
        .map(|value| value.trim().trim_matches('/').to_string())
        .filter(|value| !value.is_empty());
    let query_lower = query
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty());
    let mut entries: Vec<(String, String, u64, Option<String>)> = Vec::new();
    for object in objects {
        let key = object.key.trim_start_matches('/').to_string();
        if key.is_empty()
            || key.ends_with('/')
            || key.starts_with(ARCHIVE_INTERNAL_PREFIX)
            || !key.starts_with(prefix)
        {
            continue;
        }
        let relative = if prefix.is_empty() {
            key.clone()
        } else {
            key.strip_prefix(prefix).unwrap_or(&key).to_string()
        };
        if relative.is_empty() || relative.starts_with(ARCHIVE_INTERNAL_PREFIX) {
            continue;
        }
        if let Some(filter) = filter.as_deref() {
            if relative.as_str() != filter && !relative.starts_with(&format!("{filter}/")) {
                continue;
            }
        }
        if let Some(needle) = query_lower.as_deref() {
            if !relative.to_ascii_lowercase().contains(needle) {
                continue;
            }
        }
        entries.push((relative, key, object.size, object.etag));
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let total = entries.len();
    let page = page.max(1);
    let page_size = page_size.clamp(1, ARCHIVE_LIST_PAGE_MAX);
    let start = page.saturating_sub(1) as usize;
    let start = start.saturating_mul(page_size as usize);
    let limit = page_size as usize;
    let mut items = Vec::new();
    for (relative, key, size, etag) in entries.into_iter().skip(start).take(limit) {
        let metadata = match read_archive_metadata(drive, archive_bucket, &key).await {
            Ok(metadata) => metadata,
            Err(error) => {
                log::warn!(
                    "drive gbarchive listing metadata ignored for {archive_bucket}/{key}: {error}"
                );
                None
            }
        };
        let name = relative
            .rsplit('/')
            .next()
            .filter(|value| !value.is_empty())
            .unwrap_or(relative.as_str())
            .to_string();
        items.push(ArchiveListItem {
            name,
            path: relative,
            key,
            bucket: archive_bucket.to_string(),
            size,
            etag,
            modified: metadata.as_ref().map(|meta| meta.archived_at.clone()),
            archived_by: metadata.as_ref().map(|meta| meta.archived_by.clone()),
            archived_at: metadata.as_ref().map(|meta| meta.archived_at.clone()),
            reason: metadata.as_ref().and_then(|meta| meta.reason.clone()),
            record_link: metadata.as_ref().and_then(|meta| meta.record_link.clone()),
            checksum_sha256: metadata
                .as_ref()
                .map(|meta| meta.checksum_sha256.clone()),
            original_bucket: metadata
                .as_ref()
                .map(|meta| meta.original_bucket.clone()),
            original_key: metadata.as_ref().map(|meta| meta.original_key.clone()),
            original_path: metadata
                .as_ref()
                .map(|meta| meta.original_path.clone()),
            retention_until: metadata
                .as_ref()
                .and_then(|meta| meta.retention_until.clone()),
        });
    }
    let has_more = start.saturating_add(items.len()) < total;
    Ok(ArchiveListData {
        items,
        total,
        page,
        page_size,
        has_more,
    })
}

pub async fn list_archive_audit(
    drive: &dyn DriveRepository,
    archive_bucket: &str,
    limit: usize,
) -> Result<Vec<ArchiveAuditEvent>, ArchiveError> {
    let keys = match drive
        .list_objects(archive_bucket, Some(ARCHIVE_AUDIT_PREFIX))
        .await
    {
        Ok(keys) => keys,
        Err(error) if is_missing_bucket_error(&error) => return Ok(Vec::new()),
        Err(error) => {
            return Err(ArchiveError::Storage(format!(
                "Archive audit listing failed for {archive_bucket}: {error}"
            )));
        }
    };
    let mut keys: Vec<String> = keys
        .into_iter()
        .filter(|key| key.starts_with(ARCHIVE_AUDIT_PREFIX) && key.ends_with(".json"))
        .collect();
    keys.sort();
    keys.reverse();
    let limit = limit.clamp(1, ARCHIVE_AUDIT_LIMIT_MAX);
    let mut events = Vec::new();
    for key in keys.into_iter().take(limit) {
        match drive.get_object(archive_bucket, &key).await {
            Ok(bytes) => match serde_json::from_slice::<ArchiveAuditEvent>(&bytes) {
                Ok(event) => events.push(event),
                Err(error) => {
                    log::warn!(
                        "drive gbarchive audit event ignored for {archive_bucket}/{key}: {error}"
                    );
                }
            },
            Err(error) => {
                log::warn!(
                    "drive gbarchive audit read failed for {archive_bucket}/{key}: {error}"
                );
            }
        }
    }
    Ok(events)
}
