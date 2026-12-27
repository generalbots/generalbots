//! File version history (GB7-14).
//!
//! Every overwrite of an existing object first copies the previous revision to
//! `.versions/{user}/{path}/{timestamp}` in the same bucket. The history is
//! therefore durable (it survives a reload, a restart and a different device)
//! unlike the old localStorage-only snapshots.

use super::*;
use serde::Deserialize;

const VERSIONS_ROOT: &str = ".versions";
const VERSIONS_KEPT: usize = 20;

#[derive(Debug, Deserialize)]
pub struct VersionListBody {
    pub path: String,
    #[serde(default)]
    pub bucket: Option<String>,
    #[serde(default)]
    pub scope: Option<FileScope>,
    #[serde(default)]
    pub user_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct VersionRestoreBody {
    pub path: String,
    pub version: String,
    #[serde(default)]
    pub bucket: Option<String>,
    #[serde(default)]
    pub scope: Option<FileScope>,
    #[serde(default)]
    pub user_id: Option<String>,
}

fn versions_prefix(_scope: &FileScope, _uid: &str, key: &str) -> String {
    // `key` already carries the caller's scope prefix (`users/{id}/…` for user
    // scope, relative for bot scope) — every caller builds it with
    // `resolve_scope_prefix`. Prepending the scope again produced
    // `.versions/users/u/users/u/…`, so a restore listed a path that did not
    // match the next snapshot (#1714).
    format!("{VERSIONS_ROOT}/{key}/")
}

/// Revisions written before #1714 carry the scope prefix twice. They stay
/// readable and restorable; new snapshots use the corrected single prefix.
fn legacy_versions_prefix(scope: &FileScope, uid: &str, key: &str) -> String {
    format!("{VERSIONS_ROOT}/{}{key}/", resolve_scope_prefix(scope, uid))
}

/// A restore may only copy from the file's own history. The stored version key
/// must extend the prefix (an exact prefix is a directory, not a revision).
fn version_belongs_to_file(allowed_prefix: &str, version: &str) -> bool {
    version.len() > allowed_prefix.len() && version.starts_with(allowed_prefix)
}

/// What happened to the revision a replace is about to overwrite (#3762).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SnapshotOutcome {
    /// The key (or its bucket) does not exist yet, so a first creation
    /// promises no previous revision and may proceed.
    NewObject,
    /// The previous bytes — including a legitimate zero-byte revision — are
    /// safely stored at `version_key`.
    Preserved { version_key: String, size: u64 },
    /// The previous revision could not be captured. The live bytes must stay
    /// untouched: a transient failure is not proof that the key is absent.
    Unavailable(SnapshotFailure),
}

/// Why the previous revision is unavailable. `detail` is storage diagnostics
/// for the log only — it is never sent to a client.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotFailure {
    pub retriable: bool,
    pub detail: String,
}

impl SnapshotFailure {
    fn read(detail: String) -> Self {
        Self {
            retriable: true,
            detail: format!("could not read the current object: {detail}"),
        }
    }

    fn copy(detail: String) -> Self {
        Self {
            retriable: true,
            detail: format!("could not store the previous revision: {detail}"),
        }
    }
}

/// True only when the storage answer proves the key or its bucket is absent.
///
/// A timeout, a 5xx or a transport error is *not* proof of absence: the caller
/// must keep the current bytes instead of treating them as a new object.
fn reports_absence(error: &str) -> bool {
    let error = error.to_ascii_lowercase();
    error.contains("status 404")
        || error.contains("nosuchkey")
        || error.contains("no such key")
        || error.contains("nosuchbucket")
        || error.contains("the specified key does not exist")
}

/// Copies the current object aside without applying retention. The outcome is
/// typed so a caller can never mistake a failed snapshot for a first creation.
///
/// Retention is deliberately separate (#3761): a restore must be able to keep
/// the revision it is reading before pruning the history.
async fn snapshot_current(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    key: &str,
    scope: &FileScope,
    uid: &str,
) -> SnapshotOutcome {
    match drive.get_object(bucket, key).await {
        Ok(existing) => {
            let size = existing.len() as u64;
            let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ").to_string();
            let version_key = format!("{}{}", versions_prefix(scope, uid, key), stamp);
            if let Err(error) = drive.copy_object(bucket, key, &version_key).await {
                warn!("version snapshot of {bucket}/{key} failed: {error}");
                return SnapshotOutcome::Unavailable(SnapshotFailure::copy(error));
            }
            SnapshotOutcome::Preserved { version_key, size }
        }
        Err(error) if reports_absence(&error) => SnapshotOutcome::NewObject,
        Err(error) => {
            warn!("could not read {bucket}/{key} before the replace: {error}");
            SnapshotOutcome::Unavailable(SnapshotFailure::read(error))
        }
    }
}

/// Copies the current object aside before it is overwritten. The outcome is
/// typed so a caller can never mistake a failed snapshot for a first creation.
pub async fn snapshot_before_write(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    key: &str,
    scope: &FileScope,
    uid: &str,
) -> SnapshotOutcome {
    let outcome = snapshot_current(drive, bucket, key, scope, uid).await;
    if matches!(&outcome, SnapshotOutcome::Preserved { .. }) {
        prune_versions(drive, bucket, scope, uid, key, None).await;
    }
    outcome
}

/// Guards every replace path: either the previous revision is safe (or the key
/// is genuinely new), or the caller receives a retriable refusal and must not
/// touch the live object. The message carries no storage detail.
pub fn require_previous_revision(
    outcome: SnapshotOutcome,
) -> Result<SnapshotOutcome, (StatusCode, Json<serde_json::Value>)> {
    match outcome {
        SnapshotOutcome::Unavailable(failure) => {
            warn!("replace refused, previous revision unavailable: {}", failure.detail);
            let status = if failure.retriable {
                StatusCode::SERVICE_UNAVAILABLE
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            Err(err(
                status,
                "The previous revision could not be saved, so nothing was replaced. Try again.",
            ))
        }
        kept => Ok(kept),
    }
}

/// Keeps the newest `VERSIONS_KEPT` revisions; the list is already sorted by
/// key, and the timestamp format sorts lexicographically.
///
/// `pinned` is the revision a restore is reading/copying. It is never deleted,
/// so the operation can never prune its own source (#3761).
async fn prune_versions(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    scope: &FileScope,
    uid: &str,
    key: &str,
    pinned: Option<&str>,
) {
    let prefix = versions_prefix(scope, uid, key);
    let Ok(mut objects) = drive
        .list_objects_with_metadata(bucket, Some(&prefix))
        .await
    else {
        return;
    };
    if objects.len() <= VERSIONS_KEPT {
        return;
    }
    objects.sort_by(|a, b| a.key.cmp(&b.key));
    let excess = objects.len() - VERSIONS_KEPT;
    let mut deleted = 0;
    for object in objects {
        if deleted >= excess {
            break;
        }
        if pinned == Some(object.key.as_str()) {
            continue;
        }
        match drive.delete_object(bucket, &object.key).await {
            Ok(()) => deleted += 1,
            Err(error) => warn!("could not prune version {}: {error}", object.key),
        }
    }
}

/// Restores `version` over `key` in the order required by #3761:
///
/// 1. pin the selected revision's bytes before any retention work runs;
/// 2. preserve the current object as a new snapshot (without pruning);
/// 3. write the pinned bytes to the live key (the restore commits here);
/// 4. only then apply retention, keeping the pinned revision.
///
/// A failed write leaves the live key untouched and removes the snapshot this
/// call added, so the history is unchanged and a retry can succeed.
pub(crate) async fn restore_revision(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    bucket: &str,
    key: &str,
    version: &str,
    scope: &FileScope,
    uid: &str,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let pinned = drive
        .get_object(bucket, version)
        .await
        .map_err(|error| err(StatusCode::INTERNAL_SERVER_ERROR, &error))?;
    let outcome = snapshot_current(drive, bucket, key, scope, uid).await;
    let snapshot_key = match require_previous_revision(outcome)? {
        SnapshotOutcome::Preserved { version_key, .. } => Some(version_key),
        _ => None,
    };
    if let Err(error) = drive.put_object(bucket, key, pinned, None).await {
        if let Some(snapshot_key) = snapshot_key {
            if let Err(cleanup) = drive.delete_object(bucket, &snapshot_key).await {
                warn!("could not discard snapshot after failed restore: {cleanup}");
            }
        }
        return Err(err(StatusCode::INTERNAL_SERVER_ERROR, &error));
    }
    prune_versions(drive, bucket, scope, uid, key, Some(version)).await;
    Ok(())
}

/// POST /api/files/versions/list
pub async fn list_versions(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<VersionListBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let scope = req.scope.clone().unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, req.user_id.as_deref());
    let bucket = resolve_bucket(
        &state,
        req.bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let key = format!(
        "{}{}",
        resolve_scope_prefix(&scope, &uid),
        normalize_path(&req.path)
    );
    let prefix = versions_prefix(&scope, &uid, &key);
    let legacy = legacy_versions_prefix(&scope, &uid, &key);
    let mut by_key: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
    for candidate in [prefix, legacy] {
        let objects = drive
            .list_objects_with_metadata(&bucket, Some(&candidate))
            .await
            .map_err(|error| err(StatusCode::INTERNAL_SERVER_ERROR, &error))?;
        for object in objects {
            by_key.insert(object.key, object.size);
        }
    }
    let mut versions: Vec<serde_json::Value> = by_key
        .into_iter()
        .map(|(key, size)| {
            let stamp = key.rsplit('/').next().unwrap_or("").to_string();
            serde_json::json!({
                "version": key,
                "stamp": stamp,
                "size": size,
            })
        })
        .collect();
    versions.sort_by(|a, b| b["stamp"].as_str().cmp(&a["stamp"].as_str()));
    Ok(Json(serde_json::json!({
        "path": req.path,
        "versions": versions,
    })))
}

/// POST /api/files/versions/restore
pub async fn restore_version(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<VersionRestoreBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let scope = req.scope.clone().unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, req.user_id.as_deref());
    let bucket = resolve_bucket(
        &state,
        req.bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let key = format!(
        "{}{}",
        resolve_scope_prefix(&scope, &uid),
        normalize_path(&req.path)
    );
    // The version must live under this file's own history: a caller cannot ask
    // the endpoint to copy an arbitrary object over a target. Revisions from
    // before #1714 carry the doubled scope prefix and stay restorable.
    let allowed_prefixes = [
        versions_prefix(&scope, &uid, &key),
        legacy_versions_prefix(&scope, &uid, &key),
    ];
    if !allowed_prefixes
        .iter()
        .any(|prefix| version_belongs_to_file(prefix, &req.version))
    {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "version does not belong to this file",
        ));
    }
    let version_size = drive
        .get_object_metadata(&bucket, &req.version)
        .await
        .ok()
        .flatten()
        .map(|metadata| metadata.size)
        .unwrap_or(0);
    let old_size = drive
        .get_object_metadata(&bucket, &key)
        .await
        .ok()
        .flatten()
        .map(|metadata| metadata.size)
        .unwrap_or(0);
    let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(&user));
    let reservation = crate::storage_ledger::reserve_write(
        &state.conn,
        &bucket,
        &key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
        version_size,
        old_size,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;
    // #2799 / GHSA-7g4m-qrx4-c49j — the restore overwrites the live key, so
    // every public link bound to it must be revoked first: otherwise an old
    // token would serve the restored (possibly private) revision. Revocation
    // is fail-closed — a DB failure returns 500 and no copy happens.
    if let Err(error) = revoke_links_for_key(&state, &bucket, &key) {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err(error);
    }
    // #3761 / #3762 — pin the selected revision and keep the revision we are
    // about to replace before writing the target. Retention runs only after
    // the write succeeds. If the snapshot cannot be stored the restore is
    // refused and the live object keeps its bytes; success is never reported
    // without the promised revision.
    if let Err(error) = restore_revision(drive, &bucket, &key, &req.version, &scope, &uid).await {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err(error);
    }
    crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
    invalidate_quota();
    Ok(Json(
        serde_json::json!({ "success": true, "path": req.path }),
    ))
}

#[cfg(test)]
#[path = "version_list_body_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "version_snapshot_tests.rs"]
mod snapshot_tests;

#[cfg(test)]
#[path = "version_restore_tests.rs"]
mod version_restore_tests;

