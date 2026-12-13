use super::*;

pub async fn empty_trash(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<EmptyTrashBody>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let uid = effective_uid(&state, &user, req.user_id.as_deref());

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        id: String,
        #[diesel(sql_type = Text)]
        bucket: String,
        #[diesel(sql_type = Text)]
        path: String,
        #[diesel(sql_type = Bool)]
        is_dir: bool,
    }

    let rows = match diesel::sql_query(
        "SELECT id::text AS id, bucket, path, is_dir FROM drive_trash WHERE user_id = $1",
    )
    .bind::<Text, _>(&uid)
    .load::<Row>(&mut conn)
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

    let mut failed = 0usize;
    for row in &rows {
        let mut row_failed = false;
        if row.is_dir {
            // A trashed folder keeps every child under its prefix; deleting
            // the row path alone orphaned the whole tree in .trash/.
            let prefix = format!("{}/", row.path.trim_end_matches('/'));
            if let Ok(keys) = drive.list_objects(&row.bucket, Some(&prefix)).await {
                for key in keys {
                    if revoke_links_for_key(&state, &row.bucket, &key).is_err() {
                        row_failed = true;
                        continue;
                    }
                    if let Err(e) = drive.delete_object(&row.bucket, &key).await {
                        log::warn!(
                            "Failed to delete trashed object {}/{}: {e}",
                            row.bucket,
                            key
                        );
                        row_failed = true;
                    }
                }
            } else {
                row_failed = true;
            }
        }
        if !row_failed && revoke_links_for_key(&state, &row.bucket, &row.path).is_err() {
            row_failed = true;
        }
        if !row_failed {
            if let Err(e) = drive.delete_object(&row.bucket, &row.path).await {
                log::warn!(
                    "Failed to delete trashed object {}/{}: {e}",
                    row.bucket,
                    row.path
                );
                row_failed = true;
            }
        }
        if row_failed {
            failed += 1;
            continue;
        }
        if let Err(e) = diesel::sql_query("DELETE FROM drive_trash WHERE id::text = $1")
            .bind::<Text, _>(&row.id)
            .execute(&mut conn)
        {
            log::warn!("Failed to clear trash row {}: {e}", row.id);
            failed += 1;
        }
    }

    invalidate_quota();

    if failed > 0 {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!(
                    "Failed to delete {failed} trashed item(s); they remain in the Recycle Bin and can be retried."
                ),
                "failed": failed,
            })),
        ));
    }

    Ok(Json(SuccessResponse { success: true }))
}
