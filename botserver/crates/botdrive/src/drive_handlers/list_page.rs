//! #3730 — bounded immediate-child page helpers.
//!
//! Kept separate from the HTTP handlers so `list_files.rs` stays small. The
//! recursive listing helpers remain in `list_files.rs` for search, copy and
//! older callers that really need every descendant.

use super::*;
use botlib::traits::{DriveChildrenPage, DriveListEntry, DriveRepository};

/// First page of immediate children. Small enough for a quick first fold,
/// large enough to avoid a second request on ordinary folders.
const DEFAULT_PAGE_LIMIT: u32 = 200;
const MAX_PAGE_LIMIT: u32 = 500;

pub(super) fn page_limit(params: &ListFilesParams) -> usize {
    params
        .limit
        .unwrap_or(DEFAULT_PAGE_LIMIT)
        .clamp(1, MAX_PAGE_LIMIT) as usize
}

pub(super) fn wants_page(params: &ListFilesParams) -> bool {
    params.limit.is_some() || params.continuation.is_some()
}

fn is_missing_bucket_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    lower.contains("nosuchbucket")
        || lower.contains("no such bucket")
        || lower.contains("bucket does not exist")
}

fn is_internal_entry(name: &str) -> bool {
    name == ".versions" || name == ".trash"
}

fn child_path(prefix: &str, name: &str) -> String {
    let trimmed = prefix.trim_end_matches('/');
    if trimmed.is_empty() {
        name.to_string()
    } else {
        format!("{trimmed}/{name}")
    }
}

/// Merge a storage page of direct objects and common prefixes into Drive
/// rows. Folder markers and common prefixes are deduplicated; descendants can
/// never appear because the provider was asked with delimiter `/`.
pub(super) fn build_children_page_items(
    prefix: &str,
    objects: &[DriveListEntry],
    common_prefixes: &[String],
) -> Vec<FileListItem> {
    let prefix_trimmed = prefix.trim_end_matches('/');
    let mut dirs: Vec<FileListItem> = Vec::new();
    let mut files: Vec<FileListItem> = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for common in common_prefixes {
        if common.trim_end_matches('/') == prefix_trimmed {
            continue;
        }
        let name = common.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        if name.is_empty() || is_internal_entry(name) || !seen.insert(name.to_string()) {
            continue;
        }
        dirs.push(FileListItem {
            name: name.to_string(),
            path: child_path(prefix_trimmed, name),
            is_dir: true,
            size: 0,
            modified: None,
            is_kb: false,
            is_public: false,
            bucket: None,
            match_kind: None,
            match_location: None,
        });
    }

    for object in objects {
        if object.key.trim_end_matches('/') == prefix_trimmed {
            continue;
        }
        let relative = object
            .key
            .strip_prefix(prefix_trimmed)
            .unwrap_or(object.key.as_str())
            .trim_start_matches('/');
        let relative = relative.trim_end_matches('/');
        if relative.is_empty() || relative.contains('/') || is_internal_entry(relative) {
            continue;
        }
        if !seen.insert(relative.to_string()) {
            continue;
        }
        files.push(FileListItem {
            name: relative.to_string(),
            path: child_path(prefix_trimmed, relative),
            is_dir: false,
            size: object.size,
            modified: None,
            is_kb: object.key.contains(".gbkb"),
            is_public: false,
            bucket: None,
            match_kind: None,
            match_location: None,
        });
    }

    dirs.sort_by(|a, b| a.name.cmp(&b.name));
    files.sort_by(|a, b| a.name.cmp(&b.name));
    dirs.extend(files);
    dirs
}

/// Local folders are already one level deep; offset pagination is enough and
/// keeps the same `{items, next_cursor}` contract as OtterIO.
pub(super) fn local_page(
    items: Vec<FileListItem>,
    continuation: Option<&str>,
    limit: usize,
) -> FileListPage {
    let offset = continuation
        .and_then(|cursor| cursor.strip_prefix("local:"))
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut remaining = items.into_iter().skip(offset);
    let page: Vec<FileListItem> = remaining.by_ref().take(limit).collect();
    let next_cursor = remaining
        .next()
        .map(|_| format!("local:{}", offset.saturating_add(limit)));
    FileListPage {
        items: page,
        next_cursor,
    }
}

pub(super) async fn list_children_with_retry(
    drive: &Arc<dyn DriveRepository>,
    bucket: &str,
    prefix: &str,
    continuation: Option<&str>,
    limit: usize,
) -> Result<DriveChildrenPage, String> {
    match drive
        .list_children_page(bucket, prefix, continuation.map(String::from), limit)
        .await
    {
        Ok(page) => Ok(page),
        Err(first_error) => {
            if !is_missing_bucket_error(&first_error) {
                return Err(first_error);
            }
            // Only a confirmed missing bucket earns the extra HEAD/create/retry.
            botlog::safe_warn!(
                "drive: child listing '{prefix}' failed ({first_error}); ensuring bucket '{bucket}' exists"
            );
            if let Err(e) = drive.create_bucket_if_not_exists(bucket).await {
                log::warn!("Failed to ensure bucket '{bucket}' exists: {e}");
            }
            drive
                .list_children_page(bucket, prefix, continuation.map(String::from), limit)
                .await
        }
    }
}

pub(super) async fn list_recursive_with_retry(
    drive: &Arc<dyn DriveRepository>,
    bucket: &str,
    prefix: &str,
) -> Result<Vec<botlib::traits::DriveObjectInfo>, String> {
    match drive.list_objects_with_metadata(bucket, Some(prefix)).await {
        Ok(objects) => Ok(objects),
        Err(first_error) => {
            if !is_missing_bucket_error(&first_error) {
                return Err(first_error);
            }
            botlog::safe_warn!(
                "drive: listing '{prefix}' failed ({first_error}); ensuring bucket '{bucket}' exists"
            );
            if let Err(e) = drive.create_bucket_if_not_exists(bucket).await {
                log::warn!("Failed to ensure bucket '{bucket}' exists: {e}");
            }
            drive.list_objects_with_metadata(bucket, Some(prefix)).await
        }
    }
}
