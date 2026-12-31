use super::trash_folder::{
    folder_marker, folder_objects, remove_folder_marker, restores_as_empty_folder,
};
use super::*;

pub async fn list_trash(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<TrashQueryParams>,
) -> Result<Json<Vec<TrashItem>>, (StatusCode, Json<serde_json::Value>)> {
    let uid = effective_uid(&state, &user, params.user_id.as_deref());
    if let Ok(mut conn) = state.conn.get() {
        #[derive(QueryableByName)]
        struct Row {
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
            #[diesel(sql_type = BigInt)]
            size: i64,
            #[diesel(sql_type = Text)]
            deleted_at: String,
            #[diesel(sql_type = Text)]
            expires_at: String,
        }
        let rows = match diesel::sql_query(
            "SELECT id::text, user_id, bucket, path, original_path, is_dir, size::bigint, deleted_at::text, expires_at::text FROM drive_trash WHERE user_id = $1 ORDER BY deleted_at DESC"
        )
        .bind::<Text, _>(uid)
        .load::<Row>(&mut conn)
        {
            Ok(rows) => rows,
            Err(e) => {
                log::warn!("Failed to list trash items: {:?}", e);
                return Err(err(StatusCode::INTERNAL_SERVER_ERROR, "Could not list trash items."));
            }
        };

        let items: Vec<TrashItem> = rows
            .into_iter()
            .map(|r| TrashItem {
                id: r.id,
                user_id: r.user_id,
                bucket: r.bucket,
                path: r.path,
                original_path: r.original_path,
                is_dir: r.is_dir,
                size: r.size as u64,
                deleted_at: r.deleted_at,
                expires_at: r.expires_at,
            })
            .collect();
        return Ok(Json(items));
    }
    Err(err(StatusCode::SERVICE_UNAVAILABLE, "Trash is unavailable."))
}
pub async fn trash_file(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<DeleteFileBody>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let scope = req.scope.unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, req.user_id.as_deref());
    let bucket = resolve_bucket(
        &state,
        req.bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let prefix = resolve_scope_prefix(&scope, &uid);
    let relative = normalize_path(&req.path);
    let key = scoped_key(&prefix, &req.path);
    // GHSA-p3r3-8r4v-hmp2: bot scope must not trash another user's tree.
    if !crate::tenant_access::path_belongs_to_owner(&key, &uid) && !is_platform_admin(&state, &user)
    {
        return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
    }
    // #1640 — a distinct stamp per delete keeps repeated deletes of the same
    // path (and same-named files from different folders) from colliding.
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%S%3fZ").to_string();
    let trash_base = format!(".trash/{uid}/{stamp}");

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    // Trashing is a write on a shared path: an explicit `write` grant is
    // required when the caller acts on another owner's tree (#3031).
    let caller_id = get_user_id(&user);
    if let Some(requested_owner) = req.user_id.as_deref() {
        if !requested_owner.eq_ignore_ascii_case(&caller_id)
            && !is_platform_admin(&state, &user)
            && !caller_may_write_shared(&mut conn, &uid, &user, &bucket, &req.path)
        {
            return Err(err(
                StatusCode::FORBIDDEN,
                "This share does not allow editing",
            ));
        }
    }

    // A file is trashed as one object; a folder is trashed recursively and
    // recorded as a single row so restoring it brings the tree back together.
    if let Ok(data) = drive.get_object(&bucket, &key).await {
        let trash_key = format!("{trash_base}/{relative}");
        let size = data.len() as i64;
        drive
            .put_object(&bucket, &trash_key, data, None)
            .await
            .map_err(|e| {
                err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Trash move failed: {e}"),
                )
            })?;
        // #2799 — moving the object out of `key` changes what that key serves
        // on restore; revoke its links while the object is still present.
        revoke_links_for_key(&state, &bucket, &key)?;
        if let Err(e) = drive.delete_object(&bucket, &key).await {
            log::warn!("Failed to delete trashed object {bucket}/{key}: {e}");
        }
        diesel::sql_query(
            "INSERT INTO drive_trash (user_id, bucket, path, original_path, is_dir, size) \
             VALUES ($1, $2, $3, $4, false, $5)",
        )
        .bind::<Text, _>(&uid)
        .bind::<Text, _>(&bucket)
        .bind::<Text, _>(&trash_key)
        .bind::<Text, _>(&key)
        .bind::<BigInt, _>(size)
        .execute(&mut conn)
        .map_err(|e| {
            botlog::safe_error!("drive trash insert failed: {e}");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Could not record the trashed file",
            )
        })?;
        let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(&user));
        if let Err(error) = crate::storage_ledger::release_bytes_for_key(
            &state.conn,
            &bucket,
            &key,
            identity_user.as_deref(),
            identity_email.as_deref(),
            None,
            size.max(0) as u64,
        ) {
            log::warn!("Failed to release storage after trash move: {error}");
        }
        remove_shares_for_path(&state, &bucket, &key, &prefix, false);
        botlog::safe_info!("File moved to trash: {key} -> {trash_key}");
        return Ok(trash_changed());
    }

    let folder_prefix = format!("{}/", key.trim_end_matches('/'));
    let children = drive
        .list_objects(&bucket, Some(&folder_prefix))
        .await
        .map_err(|e| err(StatusCode::NOT_FOUND, &format!("File not found: {e}")))?;
    let Some(keys) = folder_objects(drive.as_ref(), &bucket, &key, children).await else {
        return Err(err(StatusCode::NOT_FOUND, "File not found"));
    };
    // Remove the folder marker before moving any child. A failed marker
    // delete used to be swallowed after the children were already in trash,
    // which left the folder visible and produced a half-trashed tree whose
    // restore then failed. Fail closed before touching the children.
    remove_folder_marker(&state, drive.as_ref(), &bucket, &key).await?;
    let mut total = 0i64;
    for child in keys {
        if child.ends_with('/') {
            // Directory markers carry no content but keep the empty folder
            // visible after the files are gone.
            revoke_links_for_key(&state, &bucket, &child)?;
            if let Err(e) = drive.delete_object(&bucket, &child).await {
                log::warn!("Failed to delete trashed child {bucket}/{child}: {e}");
            }
            continue;
        }
        let relative_child = child
            .strip_prefix(&prefix)
            .unwrap_or(child.as_str())
            .to_string();
        let Ok(data) = drive.get_object(&bucket, &child).await else {
            continue;
        };
        total += data.len() as i64;
        let dest = format!("{trash_base}/{relative_child}");
        if drive.put_object(&bucket, &dest, data, None).await.is_ok() {
            revoke_links_for_key(&state, &bucket, &child)?;
            if let Err(e) = drive.delete_object(&bucket, &child).await {
                log::warn!("Failed to delete trashed child {bucket}/{child}: {e}");
            }
        }
    }
    diesel::sql_query(
        "INSERT INTO drive_trash (user_id, bucket, path, original_path, is_dir, size) \
         VALUES ($1, $2, $3, $4, true, $5)",
    )
    .bind::<Text, _>(&uid)
    .bind::<Text, _>(&bucket)
    // Children were written under `{trash_base}/{relative_child}` (the scope
    // prefix stripped); storing the raw `relative` duplicated `users/{uid}`
    // and restore listed a prefix that did not exist.
    .bind::<Text, _>(&format!(
        "{trash_base}/{}",
        key.strip_prefix(&format!("{}/", prefix.trim_end_matches('/')))
            .unwrap_or(&relative)
            .trim_end_matches('/')
    ))
    .bind::<Text, _>(&key)
    .bind::<BigInt, _>(total)
    .execute(&mut conn)
    .map_err(|e| {
        botlog::safe_error!("drive trash folder insert failed: {e}");
        err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not record the trashed folder",
        )
    })?;

    remove_shares_for_path(&state, &bucket, &key, &prefix, true);
    botlog::safe_info!("Folder moved to trash: {key} -> {trash_base}/{relative}");
    let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(&user));
    if let Err(error) = crate::storage_ledger::release_bytes_for_key(
        &state.conn,
        &bucket,
        &key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
        total.max(0) as u64,
    ) {
        log::warn!("Failed to release storage after folder trash move: {error}");
    }
    Ok(trash_changed())
}
pub async fn restore_trash(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<RestoreTrashBody>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let scope = req.scope.unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, req.user_id.as_deref());

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Text)]
        bucket: String,
        #[diesel(sql_type = Text)]
        path: String,
        #[diesel(sql_type = Text)]
        original_path: String,
        #[diesel(sql_type = Bool)]
        is_dir: bool,
        #[diesel(sql_type = BigInt)]
        size: i64,
    }
    let rows = match diesel::sql_query(
        "SELECT bucket, path, original_path, is_dir, size FROM drive_trash \
         WHERE id::text = $1 AND user_id = $2",
    )
    .bind::<Text, _>(&req.id)
    .bind::<Text, _>(&uid)
    .load::<Row>(&mut conn)
    {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("Failed to load trash item: {:?}", e);
            Vec::new()
        }
    };

    let Some(row) = rows.into_iter().next() else {
        return Err(err(StatusCode::NOT_FOUND, "Trash item not found"));
    };

    let mut restored = 0usize;
    if row.is_dir {
        let prefix = format!("{}/", row.path.trim_end_matches('/'));
        let (keys, listed) = match drive.list_objects(&row.bucket, Some(&prefix)).await {
            Ok(keys) => (keys, true),
            Err(e) => {
                log::warn!("Failed to list trashed folder objects: {:?}", e);
                (Vec::new(), false)
            }
        };
        for child in keys {
            if child.ends_with('/') {
                continue;
            }
            let relative = child.strip_prefix(&prefix).unwrap_or("");
            if relative.is_empty() {
                continue;
            }
            let destination = format!("{}/{}", row.original_path.trim_end_matches('/'), relative);
            let Ok(data) = drive.get_object(&row.bucket, &child).await else {
                continue;
            };
            let old_size = drive
                .get_object_metadata(&row.bucket, &destination)
                .await
                .ok()
                .flatten()
                .map(|metadata| metadata.size)
                .unwrap_or(0);
            let (identity_user, identity_email) =
                crate::storage_ledger::user_identity(Some(&user));
            let reservation = crate::storage_ledger::reserve_write(
                &state.conn,
                &row.bucket,
                &destination,
                identity_user.as_deref(),
                identity_email.as_deref(),
                None,
                data.len() as u64,
                old_size,
            )
            .map_err(crate::storage_ledger::quota_error_response)?;
            // #2799 — restore writes the saved bytes back to `destination`;
            // links minted for that key must not serve them afterwards.
            if let Err(error) = revoke_links_for_key(&state, &row.bucket, &destination) {
                crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
                return Err(error);
            }
            // #1640 / #3762 — restoring over a live file must not destroy it
            // silently. A missing previous revision refuses this child so the
            // trash entry stays retriable.
            if let Err(error) = require_previous_revision(
                snapshot_before_write(drive, &row.bucket, &destination, &scope, &uid).await,
            ) {
                crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
                return Err(error);
            }
            if let Err(error) = drive
                .put_object(&row.bucket, &destination, data, None)
                .await
            {
                crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
                return Err(err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Restore failed: {error}"),
                ));
            }
            crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
            revoke_links_for_key(&state, &row.bucket, &child)?;
            if let Err(e) = drive.delete_object(&row.bucket, &child).await {
                log::warn!(
                    "Failed to delete restored trashed child {}/{}: {e}",
                    row.bucket,
                    child
                );
            }
            restored += 1;
        }
        if restores_as_empty_folder(listed, restored, row.size) {
            let marker = folder_marker(&row.original_path);
            revoke_links_for_key(&state, &row.bucket, &marker)?;
            // A folder marker is a zero-byte placeholder, not file content.
            // Restoring it never replaces bytes the user can lose, so do not
            // require a version snapshot (which used to fail with 503 when the
            // marker's absent/slash-terminated key could not be read). Writing
            // it is idempotent when the folder already exists again.
            drive
                .put_object(&row.bucket, &marker, Vec::new(), None)
                .await
                .map_err(|e| {
                    err(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("Restore failed: {e}"),
                    )
                })?;
            restored = 1;
        }
    } else if let Ok(data) = drive.get_object(&row.bucket, &row.path).await {
        let old_size = drive
            .get_object_metadata(&row.bucket, &row.original_path)
            .await
            .ok()
            .flatten()
            .map(|metadata| metadata.size)
            .unwrap_or(0);
        let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(&user));
        let reservation = crate::storage_ledger::reserve_write(
            &state.conn,
            &row.bucket,
            &row.original_path,
            identity_user.as_deref(),
            identity_email.as_deref(),
            None,
            data.len() as u64,
            old_size,
        )
        .map_err(crate::storage_ledger::quota_error_response)?;
        // #2799 — the restored bytes land on `original_path`; a pre-existing
        // link to that key would otherwise keep resolving to the new content.
        if let Err(error) = revoke_links_for_key(&state, &row.bucket, &row.original_path) {
            crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
            return Err(error);
        }
        // #3762 — the restored bytes replace `original_path`; refuse the write
        // when its previous revision cannot be stored.
        if let Err(error) = require_previous_revision(
            snapshot_before_write(drive, &row.bucket, &row.original_path, &scope, &uid).await,
        ) {
            crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
            return Err(error);
        }
        if let Err(error) = drive
            .put_object(&row.bucket, &row.original_path, data, None)
            .await
        {
            crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
            return Err(err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Restore failed: {error}"),
            ));
        }
        crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
        revoke_links_for_key(&state, &row.bucket, &row.path)?;
        if let Err(e) = drive.delete_object(&row.bucket, &row.path).await {
            log::warn!(
                "Failed to delete restored trashed object {}/{}: {e}",
                row.bucket,
                row.path
            );
        }
        restored = 1;
    }
    if restored == 0 {
        return Err(err(
            StatusCode::NOT_FOUND,
            "Trash item has no objects to restore",
        ));
    }

    // Keep the row when the objects could not be written back, so the user can
    // retry instead of losing the entry.
    diesel::sql_query("DELETE FROM drive_trash WHERE id::text = $1 AND user_id = $2")
        .bind::<Text, _>(&req.id)
        .bind::<Text, _>(&uid)
        .execute(&mut conn)
        .map_err(|e| {
            botlog::safe_error!("drive trash row cleanup failed: {e}");
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Restored, but could not clear the trash entry",
            )
        })?;

    botlog::safe_info!("Trash item restored: {}", row.original_path);
    Ok(trash_changed())
}

/// Deletes trash rows whose 30-day retention has elapsed. Returns the number
/// of rows purged. Called by the background loop started in
/// [`spawn_trash_purge`] and safe to run by hand.
pub async fn purge_expired_trash(state: &Arc<AppState>) -> Result<usize, String> {
    let drive = state
        .drive
        .clone()
        .ok_or_else(|| "drive storage not configured".to_string())?;
    let mut conn = state.conn.get().map_err(|e| format!("db pool: {e}"))?;

    #[derive(QueryableByName)]
    struct Row {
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
    let rows = match diesel::sql_query(
        "SELECT id::text, user_id, bucket, path, original_path, is_dir FROM drive_trash WHERE expires_at <= NOW()",
    )
    .load::<Row>(&mut conn)
    {
        Ok(rows) => rows,
        Err(e) => {
            log::warn!("Failed to list expired trash rows: {:?}", e);
            Vec::new()
        }
    };
    if rows.is_empty() {
        return Ok(0);
    }

    let mut purged = 0usize;
    for row in &rows {
        if row.is_dir {
            let prefix = format!("{}/", row.path.trim_end_matches('/'));
            if let Ok(keys) = drive.list_objects(&row.bucket, Some(&prefix)).await {
                for key in keys {
                    revoke_links_for_key(state, &row.bucket, &key).map_err(|_| {
                        "Failed to revoke public links for expired trashed object".to_string()
                    })?;
                    if let Err(e) = drive.delete_object(&row.bucket, &key).await {
                        log::warn!(
                            "Failed to delete expired trashed object {}/{}: {e}",
                            row.bucket,
                            key
                        );
                    }
                }
            }
        } else {
            revoke_links_for_key(state, &row.bucket, &row.path).map_err(|_| {
                "Failed to revoke public links for expired trashed object".to_string()
            })?;
            if let Err(e) = drive.delete_object(&row.bucket, &row.path).await {
                log::warn!(
                    "Failed to delete expired trashed object {}/{}: {e}",
                    row.bucket,
                    row.path
                );
            }
        }
        let scope_prefix = format!("users/{}/", row.user_id);
        remove_shares_for_path(
            state,
            &row.bucket,
            &row.original_path,
            &scope_prefix,
            row.is_dir,
        );
        let deleted = diesel::sql_query("DELETE FROM drive_trash WHERE id::text = $1")
            .bind::<Text, _>(&row.id)
            .execute(&mut conn)
            .unwrap_or(0);
        purged += deleted;
    }
    botlog::safe_info!("trash purge: removed {purged} expired row(s)");
    Ok(purged)
}

/// GHSA-p3r3-8r4v-hmp2 — `trash_file` is the module's only caller of the owner
/// guard. `trash_key` rebuilds the exact key the handler feeds it (scope prefix
/// plus `scoped_key`), so the decision table is pinned with no database and no
/// Drive.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant_access::path_belongs_to_owner;

    const OWNER: &str = "6f1c2f9e-0000-4000-8000-000000000001";
    const OTHER: &str = "6f1c2f9e-0000-4000-8000-000000000002";

    fn trash_key(scope: &FileScope, owner: &str, path: &str) -> String {
        scoped_key(&resolve_scope_prefix(scope, owner), path)
    }

    #[test]
    fn trash_key_under_the_callers_users_prefix_is_accepted() {
        let key = trash_key(&FileScope::User, OWNER, "docs/report.docx");
        assert_eq!(key, format!("users/{OWNER}/docs/report.docx"));
        assert!(path_belongs_to_owner(&key, OWNER));
    }

    #[test]
    fn trash_key_under_another_users_prefix_is_rejected() {
        let path = format!("users/{OTHER}/docs/report.docx");
        let key = trash_key(&FileScope::Bot, OWNER, &path);
        assert_eq!(key, path);
        assert!(!path_belongs_to_owner(&key, OWNER));
    }

    #[test]
    fn bot_scope_trash_key_inside_the_callers_users_prefix_is_accepted() {
        for path in [
            format!("users/{OWNER}/docs/report.docx"),
            format!("/users/{OWNER}/docs/report.docx"),
            "main.gbai/acme.gbdrive/budget.xlsx".to_string(),
        ] {
            let key = trash_key(&FileScope::Bot, OWNER, &path);
            assert!(
                path_belongs_to_owner(&key, OWNER),
                "path={path:?} key={key:?}"
            );
        }
    }

    #[test]
    fn trash_traversal_cannot_promote_a_foreign_owner_to_the_caller() {
        // `normalize_path` removes `.`/`..` without stepping the key upwards,
        // so traversal can only collapse the path. Whatever still names
        // `users/<other>/` is refused, encoded segments included.
        let foreign = [
            format!("../users/{OTHER}/private.txt"),
            format!("users/../{OTHER}/private.txt"),
            format!("users/./{OTHER}/private.txt"),
            format!("/users/{OTHER}/private.txt"),
            format!("users/%2e%2e%2f{OTHER}/private.txt"),
            format!("users/{OWNER}%2f..%2f{OTHER}/private.txt"),
        ];
        for path in foreign {
            let key = trash_key(&FileScope::Bot, OWNER, &path);
            assert!(
                !path_belongs_to_owner(&key, OWNER),
                "path={path:?} key={key:?}"
            );
        }
        // Traversal written inside the caller's user scope is contained in the
        // caller's prefix instead of retargeting the other owner.
        let contained = trash_key(
            &FileScope::User,
            OWNER,
            &format!("../../{OTHER}/private.txt"),
        );
        assert!(
            contained.starts_with(&format!("users/{OWNER}/")),
            "{contained:?}"
        );
        assert!(
            !contained.contains(&format!("users/{OTHER}/")),
            "{contained:?}"
        );
        assert!(path_belongs_to_owner(&contained, OWNER));
    }
}

/// #1640 — hourly retention job. The interval is configurable for tests; the
/// default matches the 30-day promise (an expired row never survives long).
pub fn spawn_trash_purge(state: Arc<AppState>) {
    tokio::spawn(async move {
        let secs: u64 = std::env::var("GB_TRASH_PURGE_SECS")
            .ok()
            .and_then(|value| value.parse().ok())
            .filter(|value| *value >= 30)
            .unwrap_or(3600);
        log::info!("[trash] purge loop started (every {secs}s)");
        if let Err(e) = crate::storage_ledger::reconcile_storage_ledgers(
            state.drive.as_ref(),
            &state.conn,
        )
        .await
        {
            log::warn!("[storage] startup reconciliation failed: {e}");
        }
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(secs)).await;
            if let Err(e) = crate::storage_ledger::reconcile_storage_ledgers(
                state.drive.as_ref(),
                &state.conn,
            )
            .await
            {
                log::warn!("[storage] reconciliation failed: {e}");
            }
            if let Err(e) = purge_expired_trash(&state).await {
                log::warn!("[trash] purge failed: {e}");
            }
        }
    });
}
