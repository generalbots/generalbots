use super::list_page::{
    build_children_page_items, list_children_with_retry, list_recursive_with_retry, local_page,
    page_limit, wants_page,
};
use super::*;
use super::folder_delete::delete_folder_entry;

/// Reserved sample mirror namespace (`.sample/<owner>/<run>/...`) stays hidden.
pub(super) fn is_sample_key(key: &str) -> bool {
    key.split('/').any(|segment| segment == ".sample")
}

pub async fn list_files(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ListFilesParams>,
) -> Result<Json<FileListResponse>, (StatusCode, Json<serde_json::Value>)> {
    let paginated = wants_page(&params);
    let limit = page_limit(&params);
    // #1801 — one file API over local FS and OtterIO. A desktop request sets
    // backend=local (or passes a `local:<root>` bucket) and never reaches S3.
    if crate::local_fs::is_local_backend(params.backend.as_deref(), params.bucket.as_deref()) {
        let root =
            crate::local_fs::requested_root(params.root.as_deref(), params.bucket.as_deref());
        let items = crate::local_fs::list_local_files(root, params.path.as_deref())
            .await
            .map_err(|e| err(StatusCode::BAD_REQUEST, &e))?;
        if paginated {
            return Ok(Json(FileListResponse::Page(local_page(
                items,
                params.continuation.as_deref(),
                limit,
            ))));
        }
        return Ok(Json(FileListResponse::Legacy(items)));
    }
    let drive = get_drive(&state)?;
    let scope = params.scope.unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, params.user_id.as_deref());
    let bucket = resolve_bucket(
        &state,
        params.bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let prefix = resolve_scope_prefix(&scope, &uid);
    let sub_path = normalize_path(params.path.as_deref().unwrap_or(""));
    let full_prefix = if sub_path.is_empty() {
        prefix
    } else {
        format!("{}/", scoped_key(&prefix, &sub_path).trim_end_matches('/'))
    };
    // GHSA-p3r3-8r4v-hmp2: a bot-scoped listing must not enumerate another
    // user's `users/<owner>/` subtree in the shared bucket.
    if !crate::tenant_access::path_belongs_to_owner(full_prefix.trim_end_matches('/'), &uid)
        && !is_platform_admin(&state, &user)
    {
        return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
    }

    // #3730 — one delimiter page for the Explorer first fold. The legacy
    // recursive path stays for callers that need every descendant, so copy,
    // search and older API consumers keep their current behaviour.
    if paginated {
        let page = list_children_with_retry(
            drive,
            &bucket,
            &full_prefix,
            params.continuation.as_deref(),
            limit,
        )
        .await
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to list objects: {e}"),
            )
        })?;
        let objects = page.objects.into_iter().filter(|o| !is_sample_key(&o.key));
        let prefixes = page.common_prefixes.into_iter().filter(|p| !is_sample_key(p));
        let objects: Vec<_> = objects.collect();
        let common_prefixes: Vec<_> = prefixes.collect();
        let items = build_children_page_items(&full_prefix, &objects, &common_prefixes);
        return Ok(Json(FileListResponse::Page(FileListPage {
            items,
            next_cursor: page.next_cursor,
        })));
    }

    // One LIST carries key + size, so the second, identical listing was pure
    // waste: `list_objects` is just `list_objects_with_metadata` mapped to
    // keys, meaning every folder navigation hit OtterIO twice for the same
    // prefix. `create_bucket_if_not_exists` moved to the error path too — the
    // HEAD it performs on every listing only matters when the bucket is
    // actually missing (a user's personal bucket), and paying for it on every
    // request starved the CPU the handler needs.
    let objects = list_recursive_with_retry(drive, &bucket, &full_prefix)
        .await
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to list objects: {e}"),
            )
        })?;

    // Internal prefixes are not user files: versions and trash would otherwise
    // appear as folders in the listing.
    let keys: Vec<String> = objects
        .iter()
        .filter(|o| {
            !o.key.starts_with(".versions/")
                && !o.key.starts_with(".trash/")
                && !is_sample_key(&o.key)
        })
        .map(|o| o.key.clone())
        .collect();
    let meta_map: HashMap<String, u64> = objects.into_iter().map(|o| (o.key, o.size)).collect();

    let items = build_file_list_items(&full_prefix, &keys, &meta_map);
    Ok(Json(FileListResponse::Legacy(items)))
}
pub(super) fn guess_mime(file_name: &str) -> &'static str {
    let ext = file_name
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "txt" | "log" | "md" => "text/plain; charset=utf-8",
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript",
        "json" => "application/json",
        "xml" => "application/xml",
        "zip" => "application/zip",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "doc" => "application/msword",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xlsb" => "application/vnd.ms-excel.sheet.binary.macroenabled.12",
        "xls" => "application/vnd.ms-excel",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "ppt" => "application/vnd.ms-powerpoint",
        _ => "application/octet-stream",
    }
}
pub async fn delete_file(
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
    // A permanent delete on another owner's tree needs an explicit `write`
    // grant, exactly like a move or a trash action (#3031).
    let caller_id = get_user_id(&user);
    if let Some(requested_owner) = req.user_id.as_deref() {
        if !requested_owner.eq_ignore_ascii_case(&caller_id) && !is_platform_admin(&state, &user) {
            let mut conn = state
                .conn
                .get()
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;
            if !caller_may_write_shared(&mut conn, &uid, &user, &bucket, &req.path) {
                return Err(err(
                    StatusCode::FORBIDDEN,
                    "This share does not allow editing",
                ));
            }
        }
    }
    let prefix = resolve_scope_prefix(&scope, &uid);
    let key = scoped_key(&prefix, &req.path);

    // #2996 — `createFolder` stores a zero-byte `<key>/` marker while the
    // delete path normalizes the trailing slash away. Resolve the marker (or
    // any children) before treating the request as a plain object delete so an
    // empty folder can actually be removed through the public API.
    let is_file = drive
        .object_exists(&bucket, &key)
        .await
        .unwrap_or_else(|error| {
            warn!("drive delete: object check failed for {bucket}/{key}: {error}");
            false
        });
    if !is_file
        && delete_folder_entry(&state, drive, &bucket, &key, &prefix, &user).await?
    {
        invalidate_quota();
        botlog::safe_info!("Folder deleted: {key} from bucket {bucket}");
        return Ok(Json(SuccessResponse { success: true }));
    }

    // #2799 — revoke before the delete: a DB failure leaves the object intact
    // instead of leaving a live link whose key no longer holds this content.
    revoke_links_for_key(&state, &bucket, &key)?;
    let removed_size = drive
        .get_object_metadata(&bucket, &key)
        .await
        .ok()
        .flatten()
        .map(|metadata| metadata.size)
        .unwrap_or(0);
    drive.delete_object(&bucket, &key).await.map_err(|e| {
        err(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Delete failed: {e}"),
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
        removed_size,
    ) {
        warn!("drive storage release after delete failed: {error}");
    }
    remove_shares_for_path(&state, &bucket, &key, &prefix, false);
    invalidate_quota();

    botlog::safe_info!("File deleted: {key} from bucket {bucket}");
    Ok(Json(SuccessResponse { success: true }))
}
pub async fn create_folder(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateFolderBody>,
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
    let parent = normalize_path(&req.path);
    let folder_name = normalize_path(&req.name);
    let key = if parent.is_empty() {
        format!(
            "{}/",
            scoped_key(&prefix, &folder_name).trim_end_matches('/')
        )
    } else {
        format!(
            "{}/",
            scoped_key(&prefix, &format!("{parent}/{folder_name}")).trim_end_matches('/')
        )
    };

    // #2799 — a folder marker is still a write to `key`; a link minted earlier
    // for that key must not serve the new (empty) object.
    revoke_links_for_key(&state, &bucket, &key)?;
    drive
        .put_object(&bucket, &key, vec![], None)
        .await
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Create folder failed: {e}"),
            )
        })?;

    botlog::safe_info!("Folder created: {key} in bucket {bucket}");
    Ok(Json(SuccessResponse { success: true }))
}
pub async fn copy_file(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CopyFileBody>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let scope = req.scope.unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, req.user_id.as_deref());
    let prefix = resolve_scope_prefix(&scope, &uid);

    // Scope decides the bucket: a user-scope folder lives in the personal
    // bucket, not in the workspace bucket the client sent (folder copies used
    // to 404 because the listing ran against the wrong store).
    let src_bucket = resolve_bucket(
        &state,
        req.source_bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let dest_bucket = resolve_bucket(
        &state,
        req.dest_bucket.as_deref(),
        &scope,
        Some(uid.as_str()),
        None,
        &user,
    )?;
    let from_key = scoped_key(&prefix, &req.source_path);
    let to_key = scoped_key(&prefix, &req.dest_path);

    // A folder copy must clone every child; the old code copied only the
    // folder marker key (a zero-byte object) and left the contents behind.
    // Listings omit the trailing slash, so probe the marker/children too.
    let source_is_folder = req.source_path.ends_with('/') || {
        let marker = format!("{}/", from_key.trim_end_matches('/'));
        if drive.get_object(&src_bucket, &marker).await.is_ok() {
            true
        } else if drive.get_object(&src_bucket, &from_key).await.is_ok() {
            // A real object wins over a same-named prefix: never turn a file
            // into a folder move/copy.
            false
        } else {
            drive
                .list_objects(&src_bucket, Some(&marker))
                .await
                .map(|keys| !keys.is_empty())
                .unwrap_or(false)
        }
    };
    if source_is_folder {
        let source_prefix = format!("{}/", from_key.trim_end_matches('/'));
        let dest_prefix = format!("{}/", to_key.trim_end_matches('/'));
        let objects = drive
            .list_objects_with_metadata(&src_bucket, Some(&source_prefix))
            .await
            .map_err(|e| {
                err(
                    StatusCode::NOT_FOUND,
                    &format!("Source folder not found: {e}"),
                )
            })?;
        if objects.is_empty() {
            return Err(err(
                StatusCode::NOT_FOUND,
                "Source folder is empty or missing",
            ));
        }
        for object in objects {
            let relative = object
                .key
                .strip_prefix(&source_prefix)
                .unwrap_or(object.key.as_str());
            let data = drive
                .get_object(&src_bucket, &object.key)
                .await
                .map_err(|e| {
                    err(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &format!("Folder copy read failed: {e}"),
                    )
                })?;
            let destination = format!("{dest_prefix}{relative}");
            let old_size = drive
                .get_object_metadata(&dest_bucket, &destination)
                .await
                .ok()
                .flatten()
                .map(|metadata| metadata.size)
                .unwrap_or(0);
            let (identity_user, identity_email) =
                crate::storage_ledger::user_identity(Some(&user));
            let reservation = crate::storage_ledger::reserve_write(
                &state.conn,
                &dest_bucket,
                &destination,
                identity_user.as_deref(),
                identity_email.as_deref(),
                None,
                data.len() as u64,
                old_size,
            )
            .map_err(crate::storage_ledger::quota_error_response)?;
            // #2799 — each copied child overwrites its destination key, so any
            // link bound to that key must be revoked before the write.
            if let Err(error) = revoke_links_for_key(&state, &dest_bucket, &destination) {
                crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
                return Err(error);
            }
            if let Err(error) = drive
                .put_object(&dest_bucket, &destination, data, None)
                .await
            {
                crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
                return Err(err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Folder copy write failed: {error}"),
                ));
            }
            crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
        }
        botlog::safe_info!("Copied folder {from_key} -> {to_key} in bucket {dest_bucket}");
        return Ok(Json(SuccessResponse { success: true }));
    }

    let data = drive
        .get_object(&src_bucket, &from_key)
        .await
        .map_err(|e| {
            err(
                StatusCode::NOT_FOUND,
                &format!("Source file not found: {e}"),
            )
        })?;

    // #2799 — the destination now holds different bytes under the same key;
    // its public links must not survive the overwrite.
    let old_size = drive
        .get_object_metadata(&dest_bucket, &to_key)
        .await
        .ok()
        .flatten()
        .map(|metadata| metadata.size)
        .unwrap_or(0);
    let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(&user));
    let reservation = crate::storage_ledger::reserve_write(
        &state.conn,
        &dest_bucket,
        &to_key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
        data.len() as u64,
        old_size,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;
    if let Err(error) = revoke_links_for_key(&state, &dest_bucket, &to_key) {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err(error);
    }
    if let Err(error) = drive
        .put_object(&dest_bucket, &to_key, data, None)
        .await
    {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Copy failed: {error}"),
        ));
    }
    crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
    invalidate_quota();

    botlog::safe_info!("Copied {from_key} -> {to_key} in bucket {dest_bucket}");
    Ok(Json(SuccessResponse { success: true }))
}
