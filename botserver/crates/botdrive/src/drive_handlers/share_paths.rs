//! Share-row path bookkeeping for Drive move and delete (#2996).
//!
//! A `drive_shares.path` row has two stored shapes: the full object key
//! (`users/<owner>/folder/file.txt`) written by older clients and the
//! scope-relative path (`folder/file.txt`) submitted by the Drive UI. Move and
//! delete used to match only the full key, so a renamed file left the
//! recipient's row stale and a permanent delete left a dead shared entry.
//! These helpers keep both shapes in sync and remove both when the target goes
//! away (including a folder's marker and descendants).

use super::*;

/// Stored share-path forms that name `key`: the full key and, when `key` lives
/// under the scope prefix, the scope-relative path (what the Drive UI stores).
pub(super) fn share_path_candidates(key: &str, scope_prefix: &str) -> Vec<String> {
    let normalized = normalize_path(key);
    if normalized.is_empty() {
        return Vec::new();
    }
    let mut out = vec![normalized.clone()];
    let prefix = scope_prefix.trim_matches('/');
    if !prefix.is_empty() {
        let root = format!("{prefix}/");
        if let Some(relative) = normalized.strip_prefix(&root) {
            if !relative.is_empty() && !out.iter().any(|candidate| candidate == relative) {
                out.push(relative.to_string());
            }
        }
    }
    out
}

/// True when `stored` names `from` exactly, or a descendant when `folder`.
pub(super) fn share_path_matches(stored: &str, from: &str, folder: bool) -> bool {
    let stored = stored.trim_end_matches('/');
    let from = from.trim_end_matches('/');
    if from.is_empty() {
        return false;
    }
    stored == from
        || (folder
            && stored
                .strip_prefix(from)
                .is_some_and(|rest| rest.starts_with('/')))
}

/// Rewrites a stored share path for a move, preserving its full/relative form
/// and any trailing slash on folder keys.
pub(super) fn rewrite_share_path(
    stored: &str,
    from: &str,
    to: &str,
    folder: bool,
) -> Option<String> {
    if !share_path_matches(stored, from, folder) {
        return None;
    }
    let trailing = stored.ends_with('/');
    let stored_trimmed = stored.trim_end_matches('/');
    let from_trimmed = from.trim_end_matches('/');
    let to_trimmed = to.trim_end_matches('/');
    let mut rewritten = if stored_trimmed == from_trimmed {
        to_trimmed.to_string()
    } else {
        let rest = stored_trimmed.strip_prefix(from_trimmed)?;
        format!("{to_trimmed}{rest}")
    };
    if trailing {
        rewritten.push('/');
    }
    Some(rewritten)
}

fn candidate_rewrites(
    from_key: &str,
    to_key: &str,
    scope_prefix: &str,
) -> Vec<(String, String)> {
    let from_paths = share_path_candidates(from_key, scope_prefix);
    let to_paths = share_path_candidates(to_key, scope_prefix);
    let fallback_to = normalize_path(to_key);
    let mut pairs = Vec::new();
    for (index, from) in from_paths.into_iter().enumerate() {
        let to = to_paths
            .get(index)
            .cloned()
            .unwrap_or_else(|| fallback_to.clone());
        if from != to {
            pairs.push((from, to));
        }
    }
    pairs
}

#[derive(QueryableByName)]
struct SharePathRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    path: String,
}

/// #3032/#2996 — carries every share row naming `from_key` (full or relative)
/// to `to_key`. When `folder` is true, rows for the folder itself and every
/// descendant move under the new prefix. Best-effort: a bookkeeping failure
/// must never roll back an already-completed file move.
pub(super) fn sync_share_paths(
    state: &Arc<AppState>,
    from_bucket: &str,
    to_bucket: &str,
    from_key: &str,
    to_key: &str,
    scope_prefix: &str,
    folder: bool,
) {
    let pairs = candidate_rewrites(from_key, to_key, scope_prefix);
    if pairs.is_empty() {
        return;
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("drive: share path sync pool error: {e}");
            return;
        }
    };
    let rows = match diesel::sql_query(
        "SELECT id::text AS id, path FROM drive_shares WHERE bucket = $1",
    )
    .bind::<Text, _>(from_bucket)
    .load::<SharePathRow>(&mut conn)
    {
        Ok(rows) => rows,
        Err(e) => {
            warn!("drive: share path sync lookup failed for {from_bucket}: {e}");
            return;
        }
    };
    for row in rows {
        let rewritten = pairs
            .iter()
            .find_map(|(from, to)| rewrite_share_path(&row.path, from, to, folder));
        let Some(path) = rewritten else {
            continue;
        };
        if let Err(e) = diesel::sql_query(
            "UPDATE drive_shares SET bucket = $1, path = $2 WHERE id::text = $3",
        )
        .bind::<Text, _>(to_bucket)
        .bind::<Text, _>(&path)
        .bind::<Text, _>(&row.id)
        .execute(&mut conn)
        {
            warn!(
                "drive: share path sync update failed for {from_bucket}/{}: {e}",
                row.id
            );
        }
    }
}

/// #3032/#2996 — deletes every share row naming `key` (full or relative),
/// including descendants when `folder` is true, so a recipient's Shared tab
/// drops the row instead of offering a dead Open button.
pub(super) fn remove_shares_for_path(
    state: &Arc<AppState>,
    bucket: &str,
    key: &str,
    scope_prefix: &str,
    folder: bool,
) {
    let candidates = share_path_candidates(key, scope_prefix);
    if candidates.is_empty() {
        return;
    }
    let mut conn = match state.conn.get() {
        Ok(conn) => conn,
        Err(e) => {
            warn!("drive: share cleanup pool error: {e}");
            return;
        }
    };
    let rows = match diesel::sql_query(
        "SELECT id::text AS id, path FROM drive_shares WHERE bucket = $1",
    )
    .bind::<Text, _>(bucket)
    .load::<SharePathRow>(&mut conn)
    {
        Ok(rows) => rows,
        Err(e) => {
            warn!("drive: share cleanup lookup failed for {bucket}: {e}");
            return;
        }
    };
    for row in rows {
        if !candidates
            .iter()
            .any(|candidate| share_path_matches(&row.path, candidate, folder))
        {
            continue;
        }
        if let Err(e) = diesel::sql_query("DELETE FROM drive_shares WHERE id::text = $1")
            .bind::<Text, _>(&row.id)
            .execute(&mut conn)
        {
            warn!(
                "drive: share cleanup delete failed for {bucket}/{}: {e}",
                row.id
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "50f36b7a-a15f-5c1a-a34e-85258af4d548";
    const PREFIX: &str = "users/50f36b7a-a15f-5c1a-a34e-85258af4d548/";

    #[test]
    fn candidates_cover_full_key_and_scope_relative_path() {
        let key = format!("{PREFIX}UAT2996-drive-2996003/fixture.txt");
        assert_eq!(
            share_path_candidates(&key, PREFIX),
            vec![
                key.clone(),
                "UAT2996-drive-2996003/fixture.txt".to_string()
            ]
        );
        assert_eq!(
            share_path_candidates("folder/file.txt", ""),
            vec!["folder/file.txt".to_string()]
        );
    }

    #[test]
    fn relative_share_path_follows_a_file_rename() {
        let from_key = format!("{PREFIX}UAT2996-drive-2996003/fixture.txt");
        let to_key = format!("{PREFIX}UAT2996-drive-2996003/renamed.txt");
        let pairs = candidate_rewrites(&from_key, &to_key, PREFIX);
        let relative = rewrite_share_path(
            "UAT2996-drive-2996003/fixture.txt",
            &pairs[0].0,
            &pairs[0].1,
            false,
        );
        assert_eq!(relative, None, "full-key candidate must not match relative row");
        let relative = rewrite_share_path(
            "UAT2996-drive-2996003/fixture.txt",
            &pairs[1].0,
            &pairs[1].1,
            false,
        );
        assert_eq!(
            relative.as_deref(),
            Some("UAT2996-drive-2996003/renamed.txt")
        );
        let full = rewrite_share_path(&from_key, &pairs[0].0, &pairs[0].1, false);
        assert_eq!(full, Some(to_key));
    }

    #[test]
    fn folder_rename_rewrites_the_folder_row_and_descendants() {
        let from_key = format!("{PREFIX}docs");
        let to_key = format!("{PREFIX}notes");
        assert_eq!(
            rewrite_share_path(&from_key, &from_key, &to_key, true),
            Some(to_key.clone())
        );
        assert_eq!(
            rewrite_share_path(&format!("{from_key}/"), &from_key, &to_key, true),
            Some(format!("{to_key}/"))
        );
        assert_eq!(
            rewrite_share_path("docs/a.txt", "docs", "notes", true),
            Some("notes/a.txt".to_string())
        );
        assert_eq!(
            rewrite_share_path("docs-other/a.txt", "docs", "notes", true),
            None
        );
        assert_eq!(rewrite_share_path("docs/a.txt", "docs", "notes", false), None);
    }

    #[test]
    fn delete_matches_full_and_relative_rows_and_folder_descendants() {
        let key = format!("{PREFIX}folder/file.txt");
        let candidates = share_path_candidates(&key, PREFIX);
        assert!(candidates
            .iter()
            .any(|c| share_path_matches(&key, c, false)));
        assert!(candidates
            .iter()
            .any(|c| share_path_matches("folder/file.txt", c, false)));
        assert!(!candidates
            .iter()
            .any(|c| share_path_matches("folder/other.txt", c, false)));

        let folder = format!("{PREFIX}folder");
        let folder_candidates = share_path_candidates(&folder, PREFIX);
        assert!(folder_candidates
            .iter()
            .any(|c| share_path_matches("folder", c, true)));
        assert!(folder_candidates
            .iter()
            .any(|c| share_path_matches("folder/sub/file.txt", c, true)));
        assert!(!folder_candidates
            .iter()
            .any(|c| share_path_matches("folder2/file.txt", c, true)));
        assert!(!folder_candidates
            .iter()
            .any(|c| share_path_matches("folder/sub/file.txt", c, false)));
    }
}
