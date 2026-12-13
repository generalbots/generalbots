//! Restore preview: where a trashed item would land and whether that spot is
//! still occupied (#3549).
//!
//! The Recycle Bin shows the original path for every row, but the user only
//! learns about an overwrite after pressing Restore. This read-only endpoint
//! answers both questions in one request so the confirmation can name the
//! destination and warn before anything is written.

use super::*;

/// Row as recorded when the item was moved to `.trash/`.
#[derive(QueryableByName)]
struct PreviewRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    bucket: String,
    #[diesel(sql_type = Text)]
    original_path: String,
    #[diesel(sql_type = Bool)]
    is_dir: bool,
}

/// The last path segment, used as the item name in dialogs. Folder paths are
/// stored without a trailing slash; files may still carry one in old rows.
fn preview_name(original_path: &str) -> String {
    let trimmed = original_path.trim_end_matches('/');
    match trimmed.rsplit('/').next() {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => trimmed.to_string(),
    }
}

/// A folder restores into `original_path/`; a file restores onto the exact key.
fn preview_destination(original_path: &str, is_dir: bool) -> String {
    let trimmed = original_path.trim_end_matches('/').to_string();
    if is_dir {
        format!("{trimmed}/")
    } else {
        trimmed
    }
}

/// POST /api/files/trash/preview
pub async fn preview_restore(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<TrashPreviewBody>,
) -> Result<Json<Vec<TrashRestorePreview>>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let uid = effective_uid(&state, &user, req.user_id.as_deref());

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    let rows = match diesel::sql_query(
        "SELECT id::text AS id, bucket, original_path, is_dir FROM drive_trash \
         WHERE user_id = $1 ORDER BY deleted_at DESC",
    )
    .bind::<Text, _>(&uid)
    .load::<PreviewRow>(&mut conn)
    {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("Failed to list trash items for preview: {:?}", e);
            return Err(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not preview the restore destinations.",
            ));
        }
    };

    let wanted: Option<std::collections::HashSet<&str>> = req
        .ids
        .as_ref()
        .map(|ids| ids.iter().map(String::as_str).collect());

    let mut previews = Vec::with_capacity(rows.len());
    for row in rows {
        if let Some(wanted) = &wanted {
            if !wanted.contains(row.id.as_str()) {
                continue;
            }
        }
        let destination = preview_destination(&row.original_path, row.is_dir);
        let (conflict, existing_count) = destination_occupancy(drive, &row).await;
        previews.push(TrashRestorePreview {
            name: preview_name(&row.original_path),
            id: row.id,
            destination,
            original_path: row.original_path,
            is_dir: row.is_dir,
            conflict,
            existing_count,
        });
    }

    Ok(Json(previews))
}

/// Confirms whether the destination already holds content. A failed lookup is
/// reported as "no conflict": the restore path keeps its own safeguards (it
/// snapshots a replaced file) and a read error must not block the preview.
async fn destination_occupancy(
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    row: &PreviewRow,
) -> (bool, u64) {
    if row.is_dir {
        let prefix = format!("{}/", row.original_path.trim_end_matches('/'));
        match drive.list_objects(&row.bucket, Some(&prefix)).await {
            Ok(keys) => {
                let count = keys.iter().filter(|key| !key.ends_with('/')).count() as u64;
                (count > 0, count)
            }
            Err(e) => {
                log::warn!(
                    "Could not check restore destination {}/{}: {e}",
                    row.bucket,
                    prefix
                );
                (false, 0)
            }
        }
    } else {
        match drive.object_exists(&row.bucket, &row.original_path).await {
            Ok(true) => (true, 1),
            Ok(false) => (false, 0),
            Err(e) => {
                log::warn!(
                    "Could not check restore destination {}/{}: {e}",
                    row.bucket,
                    row.original_path
                );
                (false, 0)
            }
        }
    }
}

#[cfg(test)]
#[path = "trash_preview_tests.rs"]
mod tests;
