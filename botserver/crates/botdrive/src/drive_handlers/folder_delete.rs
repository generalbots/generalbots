//! Permanent delete for folder markers and folder trees (#2996).
//!
//! `createFolder` stores the visible folder as a zero-byte `<key>/` marker.
//! The public delete handler normalized the trailing slash away, so deleting
//! an empty folder returned success while the marker stayed in the listing.
//! This module resolves the marker/children behind a folder path and removes
//! them together with their public links and share rows.

use super::trash_folder::{folder_marker, parent_prefix};
use super::*;
use botlib::traits::DriveRepository;

/// Collects the marker plus listed children once each and totals their bytes.
fn folder_target_keys(marker: &str, listed: &[(String, u64)]) -> (Vec<String>, u64) {
    let mut keys = vec![marker.to_string()];
    let mut total = 0u64;
    for (key, size) in listed {
        if key != marker && !keys.iter().any(|existing| existing == key) {
            keys.push(key.clone());
        }
        total = total.saturating_add(*size);
    }
    (keys, total)
}

/// Object keys and total bytes behind the folder path `key`. Empty-marker
/// folders yield only `<key>/`. `None` means no marker and no descendants.
pub(super) async fn folder_delete_targets(
    drive: &Arc<dyn DriveRepository>,
    bucket: &str,
    key: &str,
) -> Result<Option<(Vec<String>, u64)>, (StatusCode, Json<serde_json::Value>)> {
    let marker = folder_marker(key);
    let mut marker_exists = match drive.object_exists(bucket, &marker).await {
        Ok(exists) => exists,
        Err(e) => {
            log::warn!("drive delete: folder marker check failed for {bucket}/{marker}: {e}");
            false
        }
    };
    let listed = drive
        .list_objects_with_metadata(bucket, Some(&marker))
        .await
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Delete failed: {e}"),
            )
        })?;
    // Some object stores report an empty folder's marker only in its parent
    // listing (the same rule the trash flow uses for empty folders).
    if listed.is_empty() && !marker_exists {
        let parent_keys = drive
            .list_objects(bucket, Some(&parent_prefix(key)))
            .await
            .map_err(|e| {
                err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Delete failed: {e}"),
                )
            })?;
        marker_exists = parent_keys.iter().any(|candidate| *candidate == marker);
    }
    if listed.is_empty() && !marker_exists {
        return Ok(None);
    }
    let listed: Vec<(String, u64)> = listed
        .into_iter()
        .map(|object| (object.key, object.size))
        .collect();
    Ok(Some(folder_target_keys(&marker, &listed)))
}

/// Permanently deletes a folder path (its marker and all descendants). Returns
/// `false` when no marker/child exists so the caller can keep its idempotent
/// missing-object delete path.
pub(super) async fn delete_folder_entry(
    state: &Arc<AppState>,
    drive: &Arc<dyn DriveRepository>,
    bucket: &str,
    key: &str,
    scope_prefix: &str,
    user: &AuthenticatedUser,
) -> Result<bool, (StatusCode, Json<serde_json::Value>)> {
    let Some((keys, total)) = folder_delete_targets(drive, bucket, key).await? else {
        return Ok(false);
    };
    for object_key in &keys {
        revoke_links_for_key(state, bucket, object_key)?;
    }
    for object_key in &keys {
        drive.delete_object(bucket, object_key).await.map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Delete failed: {e}"),
            )
        })?;
    }
    let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(user));
    if let Err(error) = crate::storage_ledger::release_bytes_for_key(
        &state.conn,
        bucket,
        key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
        total,
    ) {
        warn!("drive storage release after folder delete failed: {error}");
    }
    remove_shares_for_path(state, bucket, key, scope_prefix, true);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_folder_marker_is_the_delete_target() {
        let (keys, total) = folder_target_keys("users/u1/empty/", &[]);
        assert_eq!(keys, vec!["users/u1/empty/".to_string()]);
        assert_eq!(total, 0);
    }

    #[test]
    fn folder_delete_targets_include_marker_and_children_without_duplicates() {
        let listed = vec![
            ("users/u1/folder/".to_string(), 0),
            ("users/u1/folder/a.txt".to_string(), 5),
            ("users/u1/folder/sub/b.txt".to_string(), 7),
        ];
        let (keys, total) = folder_target_keys("users/u1/folder/", &listed);
        assert_eq!(
            keys,
            vec![
                "users/u1/folder/".to_string(),
                "users/u1/folder/a.txt".to_string(),
                "users/u1/folder/sub/b.txt".to_string(),
            ]
        );
        assert_eq!(total, 12);
    }
}
