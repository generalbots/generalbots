//! #4663 — `POST /api/files/archive/extract` and
//! `POST /api/files/archive/extract-entry`.
//!
//! All entries are validated and decompressed before the first Drive write,
//! so a corrupt/truncated/traversal archive can never partially overwrite a
//! destination. Destination collisions honour skip/overwrite/keep_both.

use super::archive_common::*;
use super::archive_safe::*;
use super::archive_service;
use super::archive_types::*;
use super::*;
use std::collections::HashSet;

#[derive(serde::Deserialize)]
pub struct ArchiveExtractBody {
    pub bucket: Option<String>,
    pub path: String,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub destination: Option<String>,
    pub create_folder: Option<bool>,
    pub entries: Option<Vec<String>>,
    pub conflict_policy: Option<String>,
}

#[derive(serde::Deserialize)]
pub struct ArchiveExtractEntryBody {
    pub bucket: Option<String>,
    pub path: String,
    pub entry: String,
    pub scope: Option<FileScope>,
    pub user_id: Option<String>,
    pub destination: Option<String>,
    pub conflict_policy: Option<String>,
}

struct PlannedWrite {
    source: String,
    target_rel: String,
    key: String,
    directory: bool,
    overwrite: bool,
    data: Vec<u8>,
    size: u64,
}

async fn folder_is_taken(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    candidate_key: &str,
) -> bool {
    let prefix = format!("{}/", candidate_key.trim_end_matches('/'));
    if let Ok(keys) = drive.list_objects(bucket, Some(prefix.as_str())).await {
        if !keys.is_empty() {
            return true;
        }
    }
    matches!(drive.object_exists(bucket, &prefix).await, Ok(true))
}

async fn run_extract(
    state: &Arc<AppState>,
    user: &AuthenticatedUser,
    source_bucket: Option<&str>,
    source_path: &str,
    scope: Option<&FileScope>,
    user_id: Option<&str>,
    destination: Option<&str>,
    create_folder: bool,
    selected: Option<Vec<String>>,
    conflict_policy_raw: Option<&str>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let policy = conflict_policy(conflict_policy_raw).map_err(archive_issue_response)?;
    let (resolved, clean, data) = read_archive_source(
        state,
        user,
        source_bucket,
        source_path,
        scope,
        user_id,
    )
    .await?;
    let selected_ref = selected.as_deref();
    let extracted = archive_service::extract_entries(&clean, &data, selected_ref)
        .map_err(archive_issue_response)?;
    if extracted.is_empty() {
        return Err(archive_issue_response(ArchiveIssue::new(
            "no_entries",
            "The archive contains no extractable entries",
        )));
    }
    let drive = get_drive(state)?;
    let scope_value = scope.cloned().unwrap_or_default();
    let destination_rel = safe_folder_path(destination.unwrap_or(""))
        .map_err(archive_issue_response)?;
    let mut final_dest = destination_rel.clone();
    if create_folder {
        let base_name = default_extract_folder_name(&clean);
        let mut chosen: Option<String> = None;
        for index in 0..=1000u32 {
            let candidate_name = if index == 0 {
                base_name.clone()
            } else {
                format!("{base_name} ({index})")
            };
            let candidate_rel = join_key(&destination_rel, &candidate_name);
            let candidate_key = scoped_key(&resolved.prefix, &candidate_rel);
            if !folder_is_taken(drive, &resolved.bucket, &candidate_key).await {
                chosen = Some(candidate_rel);
                break;
            }
        }
        final_dest = match chosen {
            Some(value) => value,
            None => join_key(&destination_rel, &format!("{base_name} (1000)")),
        };
    }
    let dest_scope_key = scoped_key(&resolved.prefix, &final_dest);
    ensure_owned_key(state, user, dest_scope_key.trim_end_matches('/'), &resolved.uid)?;
    let dest_prefix = if final_dest.is_empty() {
        resolved.prefix.clone()
    } else {
        format!("{}/", dest_scope_key.trim_end_matches('/'))
    };
    let existing = drive
        .list_objects(&resolved.bucket, Some(dest_prefix.as_str()))
        .await
        .unwrap_or_default();
    let mut taken: HashSet<String> = existing
        .iter()
        .filter_map(|key| key.strip_prefix(&dest_prefix))
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .collect();
    let mut writes: Vec<PlannedWrite> = Vec::new();
    let mut items: Vec<ArchiveExtractItem> = Vec::new();
    let mut skipped = 0usize;
    for entry in extracted {
        let is_directory = entry.directory;
        let desired = entry.name.clone();
        let mut chosen = desired.clone();
        let existed = taken.contains(&desired);
        let mut overwrite = false;
        match policy {
            "skip" if existed => {
                skipped += 1;
                items.push(ArchiveExtractItem {
                    source: desired.clone(),
                    path: join_key(&final_dest, &chosen),
                    action: "skipped".to_string(),
                    size: entry.size,
                });
                continue;
            }
            "fail" if existed => {
                return Err(archive_issue_response(ArchiveIssue::new(
                    "conflict",
                    format!("Destination file already exists: {}", join_key(&final_dest, &desired)),
                )));
            }
            "overwrite" if existed => {
                overwrite = true;
            }
            "keep_both" if existed && !is_directory => {
                chosen = unique_name(&desired, &taken);
            }
            _ => {}
        }
        taken.insert(chosen.clone());
        let target_rel = join_key(&final_dest, &chosen);
        let key = if is_directory {
            format!("{}/", scoped_key(&resolved.prefix, &target_rel).trim_end_matches('/'))
        } else {
            scoped_key(&resolved.prefix, &target_rel)
        };
        let marker_exists = existing.iter().any(|candidate| candidate == &key);
        if is_directory && marker_exists {
            continue;
        }
        writes.push(PlannedWrite {
            source: desired,
            target_rel: target_rel.clone(),
            key,
            directory: is_directory,
            overwrite,
            data: entry.data,
            size: entry.size,
        });
    }
    let mut written_keys: Vec<String> = Vec::new();
    let mut created = 0usize;
    let audit = audit_id();
    for write in &writes {
        if !write.overwrite && !write.directory {
            ensure_owned_key(state, user, &write.key, &resolved.uid)?;
        }
        if let Err(error) = write_archive_object(
            state,
            user,
            &scope_value,
            &resolved.uid,
            &resolved.bucket,
            &write.key,
            write.data.clone(),
            write.overwrite,
        )
        .await
        {
            for key in &written_keys {
                if let Err(delete_error) = drive.delete_object(&resolved.bucket, key).await {
                    warn!("archive extraction cleanup failed for {key}: {delete_error}");
                }
            }
            return Err(error);
        }
        if !write.overwrite {
            written_keys.push(write.key.clone());
        }
        created += 1;
        items.push(ArchiveExtractItem {
            source: write.source.clone(),
            path: write.target_rel.clone(),
            action: if write.overwrite { "replaced" } else { "created" }.to_string(),
            size: write.size,
        });
    }
    botlog::safe_info!(
        "drive archive extract audit_id={} bucket={} source={} destination={} created={} skipped={} policy={}",
        audit,
        resolved.bucket,
        clean,
        final_dest,
        created,
        skipped,
        policy
    );
    let response = ArchiveExtractResponse {
        success: true,
        created,
        failed: 0,
        skipped,
        folder: if final_dest.is_empty() {
            None
        } else {
            Some(final_dest)
        },
        entries: items,
        audit_id: audit,
        conflict_policy: policy.to_string(),
    };
    serde_json::to_value(response)
        .map(Json)
        .map_err(|error| {
            warn!("archive extract response serialization failed: {error}");
            err(StatusCode::INTERNAL_SERVER_ERROR, "Extraction completed")
        })
}

pub async fn archive_extract(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ArchiveExtractBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let selected = body.entries.filter(|entries| !entries.is_empty());
    run_extract(
        &state,
        &user,
        body.bucket.as_deref(),
        &body.path,
        body.scope.as_ref(),
        body.user_id.as_deref(),
        body.destination.as_deref(),
        body.create_folder.unwrap_or(false),
        selected,
        body.conflict_policy.as_deref(),
    )
    .await
}

pub async fn archive_extract_entry(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(body): Json<ArchiveExtractEntryBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    run_extract(
        &state,
        &user,
        body.bucket.as_deref(),
        &body.path,
        body.scope.as_ref(),
        body.user_id.as_deref(),
        body.destination.as_deref(),
        false,
        Some(vec![body.entry]),
        body.conflict_policy.as_deref(),
    )
    .await
}
