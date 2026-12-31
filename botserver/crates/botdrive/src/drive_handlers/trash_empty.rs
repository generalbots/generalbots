//! Empty Trash with per-item outcomes (#3549).
//!
//! Emptying used to be one all-or-nothing request: a partial failure answered
//! 500 and the UI could not tell which rows were already gone. The handler now
//! accepts an explicit id list (the Recycle Bin empties one row per request so
//! Cancel stops between items) and always answers with counts plus the rows
//! that must be retried.

use super::*;

#[derive(QueryableByName)]
struct TrashRow {
    #[diesel(sql_type = Text)]
    id: String,
    #[diesel(sql_type = Text)]
    user_id: String,
    #[diesel(sql_type = Text)]
    bucket: String,
    #[diesel(sql_type = Text)]
    path: String,
    #[diesel(sql_type = Text)]
    original_path: String,
    #[diesel(sql_type = Bool)]
    is_dir: bool,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    total: i64,
}

fn row_name(original_path: &str) -> String {
    match original_path.trim_end_matches('/').rsplit('/').next() {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => original_path.to_string(),
    }
}

/// Removes every stored object behind one trash row. A failure leaves the row
/// untouched so the user can retry it; `Err` carries a user-safe reason.
async fn purge_row_objects(
    state: &Arc<AppState>,
    drive: &Arc<dyn botlib::traits::DriveRepository>,
    row: &TrashRow,
) -> Result<(), &'static str> {
    if row.is_dir {
        let prefix = format!("{}/", row.path.trim_end_matches('/'));
        let keys = match drive.list_objects(&row.bucket, Some(&prefix)).await {
            Ok(keys) => keys,
            Err(e) => {
                log::warn!(
                    "Failed to list trashed folder {}/{}: {e}",
                    row.bucket,
                    prefix
                );
                return Err("Could not list the folder contents.");
            }
        };
        for key in keys {
            if revoke_links_for_key(state, &row.bucket, &key).is_err() {
                return Err("Could not revoke a public link.");
            }
            if let Err(e) = drive.delete_object(&row.bucket, &key).await {
                log::warn!(
                    "Failed to delete trashed object {}/{}: {e}",
                    row.bucket,
                    key
                );
                return Err("Could not delete the stored object.");
            }
        }
    }
    if revoke_links_for_key(state, &row.bucket, &row.path).is_err() {
        return Err("Could not revoke a public link.");
    }
    if let Err(e) = drive.delete_object(&row.bucket, &row.path).await {
        log::warn!(
            "Failed to delete trashed object {}/{}: {e}",
            row.bucket,
            row.path
        );
        return Err("Could not delete the stored object.");
    }
    // #2996 — purge happens after the share row could have been missed by an
    // older trash row; remove both full-key and UI-relative shares here too.
    let scope_prefix = format!("users/{}/", row.user_id);
    remove_shares_for_path(
        state,
        &row.bucket,
        &row.original_path,
        &scope_prefix,
        row.is_dir,
    );
    Ok(())
}

/// POST /api/files/trash/empty
pub async fn empty_trash(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<EmptyTrashBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let uid = effective_uid(&state, &user, req.user_id.as_deref());

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    let rows = match diesel::sql_query(
        "SELECT id::text AS id, user_id, bucket, path, original_path, is_dir FROM drive_trash \
         WHERE user_id = $1 ORDER BY deleted_at DESC",
    )
    .bind::<Text, _>(&uid)
    .load::<TrashRow>(&mut conn)
    {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("Failed to list trashed files to empty: {:?}", e);
            return Err(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not read the trash; nothing was deleted.",
            ));
        }
    };

    let wanted: Option<std::collections::HashSet<&str>> = req
        .ids
        .as_ref()
        .map(|ids| ids.iter().map(String::as_str).collect());

    let mut emptied = 0usize;
    let mut failures: Vec<serde_json::Value> = Vec::new();
    for row in rows {
        if let Some(wanted) = &wanted {
            if !wanted.contains(row.id.as_str()) {
                continue;
            }
        }
        if let Err(reason) = purge_row_objects(&state, drive, &row).await {
            failures.push(serde_json::json!({
                "id": row.id,
                "name": row_name(&row.original_path),
                "error": reason,
            }));
            continue;
        }
        if let Err(e) = diesel::sql_query("DELETE FROM drive_trash WHERE id::text = $1")
            .bind::<Text, _>(&row.id)
            .execute(&mut conn)
        {
            log::warn!("Failed to clear trash row {}: {e}", row.id);
            failures.push(serde_json::json!({
                "id": row.id,
                "name": row_name(&row.original_path),
                "error": "Could not clear the Recycle Bin entry.",
            }));
            continue;
        }
        emptied += 1;
    }

    if emptied > 0 {
        invalidate_quota();
    }

    let remaining = match diesel::sql_query(
        "SELECT COUNT(*)::bigint AS total FROM drive_trash WHERE user_id = $1",
    )
    .bind::<Text, _>(&uid)
    .load::<CountRow>(&mut conn)
    {
        Ok(rows) => rows.first().map(|r| r.total).unwrap_or(0),
        Err(e) => {
            log::warn!("Failed to count remaining trash rows: {e}");
            0
        }
    };

    Ok(Json(serde_json::json!({
        "success": failures.is_empty(),
        "emptied": emptied,
        "failed": failures.len(),
        "remaining": remaining,
        "failures": failures,
    })))
}
