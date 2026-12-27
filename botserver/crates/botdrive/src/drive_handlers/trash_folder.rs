//! What a trash request names when no object has its exact key, and when a
//! trashed folder restores as an empty folder.
//!
//! A folder made in Drive is a zero-byte `<key>/` marker. The local object
//! store reports that marker when the parent folder is listed, but not under
//! the folder's own prefix, so an empty folder looked missing and could not
//! be moved to the trash.

use super::*;
use botlib::traits::DriveRepository;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum FolderTarget {
    /// Objects under the folder's prefix, moved one by one.
    Children(Vec<String>),
    /// A folder whose only object is its own `<key>/` marker.
    EmptyMarker,
    Missing,
}

/// The `<key>/` object that keeps a folder visible.
pub(super) fn folder_marker(key: &str) -> String {
    format!("{}/", key.trim_end_matches('/'))
}

/// The listing prefix of the folder that holds `key` (empty at the bucket root).
pub(super) fn parent_prefix(key: &str) -> String {
    let trimmed = key.trim_end_matches('/');
    match trimmed.rfind('/') {
        Some(index) => trimmed[..=index].to_string(),
        None => String::new(),
    }
}

/// `children` is the listing under the folder's prefix; `parent_keys` the
/// listing of its parent, read only when `children` is empty.
pub(super) fn classify(key: &str, children: Vec<String>, parent_keys: &[String]) -> FolderTarget {
    if !children.is_empty() {
        return FolderTarget::Children(children);
    }
    let marker = folder_marker(key);
    if parent_keys.iter().any(|candidate| *candidate == marker) {
        FolderTarget::EmptyMarker
    } else {
        FolderTarget::Missing
    }
}

/// A folder entry comes back as an empty folder only when its trash listing
/// worked, held nothing to restore and the folder was recorded as empty; a
/// failed listing keeps the entry so the user can retry.
pub(super) fn restores_as_empty_folder(listed: bool, restored: usize, recorded_size: i64) -> bool {
    listed && restored == 0 && recorded_size == 0
}

/// The objects to move when trashing the folder at `key`, or `None` when no
/// folder exists there. `children` is the listing under the folder's prefix.
pub(super) async fn folder_objects(
    drive: &dyn DriveRepository,
    bucket: &str,
    key: &str,
    children: Vec<String>,
) -> Option<Vec<String>> {
    let parent_keys = if children.is_empty() {
        match drive.list_objects(bucket, Some(&parent_prefix(key))).await {
            Ok(keys) => keys,
            Err(e) => {
                log::warn!("Could not list the parent of {bucket}/{key}: {e}");
                Vec::new()
            }
        }
    } else {
        Vec::new()
    };
    match classify(key, children, &parent_keys) {
        FolderTarget::Children(keys) => Some(keys),
        FolderTarget::EmptyMarker => Some(Vec::new()),
        FolderTarget::Missing => None,
    }
}

/// Removes the folder's own marker, which the listing may not have returned,
/// so the trashed folder no longer shows in its parent.
pub(super) async fn remove_folder_marker(
    state: &Arc<AppState>,
    drive: &dyn DriveRepository,
    bucket: &str,
    key: &str,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let marker = folder_marker(key);
    revoke_links_for_key(state, bucket, &marker)?;
    drive.delete_object(bucket, &marker).await.map_err(|e| {
        botlog::safe_error!("drive trash folder marker delete failed for {bucket}/{marker}: {e}");
        err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not move the folder to Trash",
        )
    })
}

#[cfg(test)]
#[path = "trash_folder_tests.rs"]
mod tests;
