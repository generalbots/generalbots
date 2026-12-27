//! #4663 — `POST /api/files/archive/compress`: create a real `.zip` object in
//! Drive from selected files and/or folders, with collision handling, ledger
//! quota, version snapshot on replace and an audit id.

use super::archive_common::*;
use super::archive_safe::*;
use super::archive_service;
use super::archive_types::*;
use super::*;
use std::collections::HashSet;

#[derive(serde::Deserialize)]
pub struct ArchiveCompressBody {
    pub bucket: Option<String>,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub paths: Option<Vec<String>>,
    pub folders: Option<Vec<String>>,
    pub folder: Option<String>,
    pub destination: Option<String>,
    pub name: Option<String>,
    pub base: Option<String>,
    pub conflict_policy: Option<String>,
}

pub(crate) fn relative_archive_name(path: &str, base: &str) -> String {
    let clean_path = path.trim_matches('/');
    let clean_base = base.trim_matches('/');
    if !clean_base.is_empty() {
        if let Some(rest) = clean_path.strip_prefix(clean_base) {
            if let Some(stripped) = rest.strip_prefix('/') {
                if !stripped.is_empty() {
                    return stripped.to_string();
                }
            }
        }
    }
    clean_path
        .rsplit('/')
        .next()
        .unwrap_or(clean_path)
        .to_string()
}

pub(crate) fn default_zip_base(files: &[String], folders: &[String]) -> String {
    let total = files.len() + folders.len();
    if total != 1 {
        return "archive".to_string();
    }
    let selected = files
        .first()
        .or_else(|| folders.first())
        .map(String::as_str)
        .unwrap_or("archive");
    selected
        .trim_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("archive")
        .to_string()
}

async fn add_file_entry(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    resolved: &ArchiveScope,
    path: &str,
    entry_name: &str,
    total_source: &mut u64,
    entries: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if entries.len() >= ARCHIVE_MAX_ENTRIES {
        return Err(archive_issue_response(ArchiveIssue::new(
            "budget_exceeded",
            format!("Selection has more than {ARCHIVE_MAX_ENTRIES} entries"),
        )));
    }
    let clean_path = safe_entry_path(path.trim_matches('/'), false)
        .map_err(archive_issue_response)?;
    let clean_name = safe_entry_path(entry_name.trim_end_matches('/'), entry_name.ends_with('/'))
        .map_err(archive_issue_response)?;
    let source_key = scoped_key(&resolved.prefix, &clean_path);
    ensure_owned_key(state, user, &source_key, &resolved.uid)?;
    if let Ok(Some(meta)) = drive
        .get_object_metadata(&resolved.bucket, &source_key)
        .await
    {
        let next = (*total_source)
            .checked_add(meta.size)
            .ok_or_else(|| archive_issue_response(ArchiveIssue::new("budget_exceeded", "Source size overflowed")))?;
        if next > ARCHIVE_MAX_SOURCE_BYTES {
            return Err(archive_issue_response(ArchiveIssue::new(
                "budget_exceeded",
                format!(
                    "Compression exceeds the {} MiB source budget",
                    ARCHIVE_MAX_SOURCE_BYTES / (1024 * 1024)
                ),
            )));
        }
    }
    let data = drive
        .get_object(&resolved.bucket, &source_key)
        .await
        .map_err(|error| {
            warn!("archive compress read failed for {source_key}: {error}");
            err(StatusCode::NOT_FOUND, "A selected file was not found")
        })?;
    *total_source = (*total_source)
        .checked_add(data.len() as u64)
        .ok_or_else(|| archive_issue_response(ArchiveIssue::new("budget_exceeded", "Source size overflowed")))?;
    if *total_source > ARCHIVE_MAX_SOURCE_BYTES {
        return Err(archive_issue_response(ArchiveIssue::new(
            "budget_exceeded",
            format!(
                "Compression exceeds the {} MiB source budget",
                ARCHIVE_MAX_SOURCE_BYTES / (1024 * 1024)
            ),
        )));
    }
    let archive_name = if clean_name.ends_with('/') {
        format!("{}/", clean_name.trim_end_matches('/'))
    } else {
        clean_name
    };
    entries.push((archive_name, data));
    Ok(())
}

async fn collect_folder_entries(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    resolved: &ArchiveScope,
    folder: &str,
    total_source: &mut u64,
    entries: &mut Vec<(String, Vec<u8>)>,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let clean_folder = safe_folder_path(folder).map_err(archive_issue_response)?;
    if clean_folder.is_empty() {
        return Err(archive_issue_response(ArchiveIssue::new(
            "invalid_name",
            "Folder selection is empty",
        )));
    }
    let folder_base = clean_folder
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or("archive");
    let folder_prefix_key = scoped_key(&resolved.prefix, &clean_folder);
    ensure_owned_key(state, user, folder_prefix_key.trim_end_matches('/'), &resolved.uid)?;
    let prefix = format!("{}/", folder_prefix_key.trim_end_matches('/'));
    let keys = drive
        .list_objects(&resolved.bucket, Some(prefix.as_str()))
        .await
        .map_err(|error| {
            warn!("archive compress folder list failed for {prefix}: {error}");
            err(StatusCode::BAD_REQUEST, "Selected folder could not be listed")
        })?;
    let mut found_any = false;
    for key in keys {
        if key == prefix || key.contains("/.versions/") || key.contains("/.trash/") {
            continue;
        }
        let Some(relative) = key.strip_prefix(&prefix) else {
            continue;
        };
        if relative.is_empty() {
            continue;
        }
        let directory = relative.ends_with('/') || key.ends_with('/');
        let clean_relative = relative.trim_end_matches('/');
        if clean_relative.is_empty() {
            continue;
        }
        let entry_name = format!("{folder_base}/{clean_relative}");
        if directory {
            let clean = safe_entry_path(&entry_name, true).map_err(archive_issue_response)?;
            let directory_name = format!("{clean}/");
            if !entries.iter().any(|(name, _)| name == &directory_name) {
                entries.push((directory_name, Vec::new()));
            }
            found_any = true;
            continue;
        }
        add_file_entry(
            state,
            user,
            drive,
            resolved,
            &format!("{clean_folder}/{clean_relative}"),
            &entry_name,
            total_source,
            entries,
        )
        .await?;
        found_any = true;
    }
    if !found_any {
        let clean = safe_entry_path(&format!("{folder_base}/"), true)
            .map_err(archive_issue_response)?;
        entries.push((format!("{clean}/"), Vec::new()));
    }
    Ok(())
}

async fn pick_compress_name(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    destination_prefix: &str,
    proposed: &str,
    policy: &str,
) -> Result<(String, bool), (StatusCode, Json<serde_json::Value>)> {
    let existing = drive
        .list_objects(bucket, Some(destination_prefix))
        .await
        .unwrap_or_default();
    let taken: HashSet<String> = existing
        .iter()
        .filter_map(|key| key.strip_prefix(destination_prefix))
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    let exists = taken.contains(proposed);
    match policy {
        "overwrite" | "replace" => Ok((proposed.to_string(), exists)),
        "keep_both" => {
            if exists {
                Ok((unique_name(proposed, &taken), false))
            } else {
                Ok((proposed.to_string(), false))
            }
        }
        "skip" | "fail" => {
            if exists {
                Err(archive_issue_response(ArchiveIssue::new(
                    "conflict",
                    format!("A file named {proposed} already exists"),
                )))
            } else {
                Ok((proposed.to_string(), false))
            }
        }
        _ => Err(archive_issue_response(ArchiveIssue::new(
            "invalid_conflict_policy",
            "Unsupported conflict policy",
        ))),
    }
}

pub async fn archive_compress(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ArchiveCompressBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let policy = conflict_policy(body.conflict_policy.as_deref()).map_err(archive_issue_response)?;
    let resolved = resolve_archive_scope(
        &state,
        &user,
        body.bucket.as_deref(),
        body.scope.as_ref(),
        body.user_id.as_deref(),
    )?;
    let drive = get_drive(&state)?;
    let destination_rel = safe_folder_path(body.destination.as_deref().unwrap_or(""))
        .map_err(archive_issue_response)?;
    let dest_key = scoped_key(&resolved.prefix, &destination_rel);
    ensure_owned_key(&state, &user, dest_key.trim_end_matches('/'), &resolved.uid)?;
    let base_rel = match body.base.as_deref() {
        Some(raw) => safe_folder_path(raw).map_err(archive_issue_response)?,
        None => destination_rel.clone(),
    };
    let files: Vec<String> = body
        .paths
        .unwrap_or_default()
        .into_iter()
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
        .collect();
    let mut folders: Vec<String> = body
        .folders
        .unwrap_or_default()
        .into_iter()
        .map(|path| path.trim().to_string())
        .filter(|path| !path.is_empty())
        .collect();
    if let Some(folder) = body.folder {
        if !folder.trim().is_empty() {
            folders.push(folder.trim().to_string());
        }
    }
    if files.is_empty() && folders.is_empty() {
        return Err(archive_issue_response(ArchiveIssue::new(
            "no_entries",
            "Select files or folders to compress",
        )));
    }
    let default_base = default_zip_base(&files, &folders);
    let proposed_name = sanitize_zip_name(body.name.as_deref(), &default_base)
        .map_err(archive_issue_response)?;
    let destination_prefix = if destination_rel.is_empty() {
        resolved.prefix.clone()
    } else {
        format!("{}/", dest_key.trim_end_matches('/'))
    };
    let (name, overwrite) = pick_compress_name(
        drive,
        &resolved.bucket,
        &destination_prefix,
        &proposed_name,
        policy,
    )
    .await?;
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut total_source = 0u64;
    for folder in &folders {
        collect_folder_entries(
            &state,
            &user,
            drive,
            &resolved,
            folder,
            &mut total_source,
            &mut entries,
        )
        .await?;
    }
    for file in &files {
        let clean = safe_entry_path(file.trim_matches('/'), false).map_err(archive_issue_response)?;
        let entry_name = relative_archive_name(&clean, &base_rel);
        add_file_entry(
            &state,
            &user,
            drive,
            &resolved,
            &clean,
            &entry_name,
            &mut total_source,
            &mut entries,
        )
        .await?;
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let zip_bytes = archive_service::compress_zip(&entries).map_err(archive_issue_response)?;
    let entry_count = entries.len();
    let target_rel = join_key(&destination_rel, &name);
    let target_key = scoped_key(&resolved.prefix, &target_rel);
    ensure_owned_key(&state, &user, &target_key, &resolved.uid)?;
    let scope_value = body.scope.unwrap_or_default();
    write_archive_object(
        &state,
        &user,
        &scope_value,
        &resolved.uid,
        &resolved.bucket,
        &target_key,
        zip_bytes.clone(),
        overwrite,
    )
    .await?;
    let audit = audit_id();
    botlog::safe_info!(
        "drive archive compress audit_id={} bucket={} destination={} entries={} bytes={} policy={}",
        audit,
        resolved.bucket,
        target_rel,
        entry_count,
        zip_bytes.len(),
        policy
    );
    let response = ArchiveCompressResponse {
        success: true,
        bucket: resolved.bucket,
        path: target_rel,
        name,
        size: zip_bytes.len() as u64,
        entry_count,
        audit_id: audit,
        conflict_policy: policy.to_string(),
    };
    serde_json::to_value(response)
        .map(Json)
        .map_err(|error| {
            warn!("archive compress response serialization failed: {error}");
            err(StatusCode::INTERNAL_SERVER_ERROR, "Compression completed")
        })
}
