use super::*;

pub async fn move_file(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<MoveFileBody>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;
    let scope = req.scope.unwrap_or_else(FileScope::default);
    let uid = effective_uid(&state, &user, req.user_id.as_deref());
    let prefix = resolve_scope_prefix(&scope, &uid);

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
    // Acting on another owner's tree is a shared write: require an explicit
    // `write` grant for the source path. Admins keep their existing bypass,
    // and a caller touching their own tree is unaffected (#3031).
    let caller_id = get_user_id(&user);
    if let Some(requested_owner) = req.user_id.as_deref() {
        if !requested_owner.eq_ignore_ascii_case(&caller_id) && !is_platform_admin(&state, &user) {
            let mut conn = state
                .conn
                .get()
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;
            if !caller_may_write_shared(&mut conn, &uid, &user, &src_bucket, &req.source_path) {
                return Err(err(
                    StatusCode::FORBIDDEN,
                    "This share does not allow editing",
                ));
            }
        }
    }

    let from_key = scoped_key(&prefix, &req.source_path);
    let to_key = scoped_key(&prefix, &req.dest_path);
    // GHSA-p3r3-8r4v-hmp2: a bot-scope request must not move or copy another
    // user's `users/<owner>/` subtree just because no user_id was supplied.
    if !is_platform_admin(&state, &user) {
        for key in [&from_key, &to_key] {
            if !crate::tenant_access::path_belongs_to_owner(key, &caller_id) {
                return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
            }
        }
    }

    let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(&user));
    let src_scope = crate::storage_ledger::resolve_scope_for_key(
        &state.conn,
        &src_bucket,
        &from_key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;
    let dest_scope = crate::storage_ledger::resolve_scope_for_key(
        &state.conn,
        &dest_bucket,
        &to_key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;
    let same_org = src_scope.org_id == dest_scope.org_id;

    // Listings send folder paths without the trailing slash; treat a path as
    // a folder when its marker object exists or children live under it.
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
    // Folder move: copy every child, then delete the sources only after all
    // writes succeeded (renaming a folder used to move just its marker).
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
        let mut moved_bytes = 0u64;
        for object in &objects {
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
                        &format!("Folder move read failed: {e}"),
                    )
                })?;
            let destination = format!("{dest_prefix}{relative}");
            let child_size = data.len() as u64;
            let old_size = if same_org {
                drive
                    .get_object_metadata(&dest_bucket, &destination)
                    .await
                    .ok()
                    .flatten()
                    .map(|metadata| metadata.size)
                    .unwrap_or(0)
            } else {
                0
            };
            let net_bytes = if same_org {
                -(old_size.min(i64::MAX as u64) as i64)
            } else {
                child_size.min(i64::MAX as u64) as i64
            };
            let reservation = crate::storage_ledger::reserve_for_scope(
                &state.conn,
                &dest_scope,
                net_bytes,
            )
            .map_err(crate::storage_ledger::quota_error_response)?;
            // #2799 — a move writes each child to a new key, which may already
            // have a live public link pointing at it.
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
                    &format!("Folder move write failed: {error}"),
                ));
            }
            crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
            if !same_org {
                moved_bytes = moved_bytes.saturating_add(child_size);
            }
        }
        // #2996 — carry folder/descendant share rows with the renamed tree,
        // whatever shape (full key or UI-relative path) the row stored.
        sync_share_paths(
            &state,
            &src_bucket,
            &dest_bucket,
            &from_key,
            &to_key,
            &prefix,
            true,
        );
        for object in &objects {
            // #2799 — links bound to a moved-away source key must not survive.
            revoke_links_for_key(&state, &src_bucket, &object.key)?;
            if let Err(error) = drive.delete_object(&src_bucket, &object.key).await {
                warn!("Move: failed to delete source {}: {error}", object.key);
            }
        }
        if !same_org {
            if let Err(error) = crate::storage_ledger::release_bytes_for_scope(
                &state.conn,
                &src_scope,
                moved_bytes,
            ) {
                warn!("Move: source storage release failed: {error}");
            }
        }
        invalidate_quota();
        botlog::safe_info!("Moved folder {from_key} -> {to_key}");
        return Ok(Json(SuccessResponse { success: true }));
    }

    let data = drive
        .get_object(&src_bucket, &from_key)
        .await
        .map_err(|e| err(StatusCode::NOT_FOUND, &format!("Source not found: {e}")))?;
    let source_size = data.len() as u64;
    let old_size = if same_org {
        drive
            .get_object_metadata(&dest_bucket, &to_key)
            .await
            .ok()
            .flatten()
            .map(|metadata| metadata.size)
            .unwrap_or(0)
    } else {
        0
    };
    let net_bytes = if same_org {
        -(old_size.min(i64::MAX as u64) as i64)
    } else {
        source_size.min(i64::MAX as u64) as i64
    };
    let reservation = crate::storage_ledger::reserve_for_scope(
        &state.conn,
        &dest_scope,
        net_bytes,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;

    // #2799 — revoke both ends of the rename: the destination is overwritten
    // and the source is removed, so neither key may keep a live link.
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
            &format!("Move (write) failed: {error}"),
        ));
    }
    crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);

    revoke_links_for_key(&state, &src_bucket, &from_key)?;
    if let Err(e) = drive.delete_object(&src_bucket, &from_key).await {
        warn!("Move: failed to delete source {from_key}: {e}");
    }
    if !same_org {
        if let Err(error) = crate::storage_ledger::release_bytes_for_scope(
            &state.conn,
            &src_scope,
            source_size,
        ) {
            warn!("Move: source storage release failed: {error}");
        }
    }
    sync_share_paths(
        &state,
        &src_bucket,
        &dest_bucket,
        &from_key,
        &to_key,
        &prefix,
        false,
    );
    invalidate_quota();

    botlog::safe_info!("Moved {from_key} -> {to_key}");
    Ok(Json(SuccessResponse { success: true }))
}
pub async fn recent_files(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<RecentQueryParams>,
) -> Result<Json<Vec<FileListItem>>, (StatusCode, Json<serde_json::Value>)> {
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
    // drive_files stores bucket-relative keys: `{workspace}.gbai/...` inside
    // an org bucket and `{bot}.gbdialog/...` inside a standalone `{bot}.gbai`
    // bucket. Filtering by the bucket name (e.g. `default.gborg`) matched no
    // row, so Recent was permanently empty in the org layout.
    let indexed_prefix = if let Some(org) = bucket.strip_suffix(".gborg") {
        format!("{org}.gbai/")
    } else if let Some(bot) = bucket.strip_suffix(".gbai") {
        format!("{bot}.")
    } else {
        format!("{bucket}/")
    };

    // The index stores bucket-relative keys. In the user scope those keys are
    // `users/{uid}/...`; in the bot scope they carry the bot/workspace prefix
    // (`{bot}.` or `{org}.gbai/`). Filtering both scopes with the bot prefix
    // returned bot-scoped rows for a user request, and opening them prefixed
    // the path a second time (#1709).
    let db_prefix = if prefix.is_empty() {
        indexed_prefix.clone()
    } else {
        prefix.clone()
    };
    if let Ok(mut conn) = state.conn.get() {
        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Text)]
            file_path: String,
            #[diesel(sql_type = diesel::sql_types::Text)]
            file_type: String,
            #[diesel(sql_type = Nullable<BigInt>)]
            file_size: Option<i64>,
            #[diesel(sql_type = Nullable<Timestamptz>)]
            last_modified: Option<chrono::DateTime<chrono::Utc>>,
        }
        let rows = diesel::sql_query(
            "SELECT file_path, file_type, file_size, last_modified FROM drive_files WHERE file_path LIKE $1 || '%' AND indexed = true ORDER BY last_modified DESC NULLS LAST LIMIT 50"
        )
        .bind::<Text, _>(&db_prefix)
        .load::<Row>(&mut conn);

        if let Ok(values) = rows {
            // An empty result is not "no recent files": it means the index has
            // no rows yet (fresh drive, indexing disabled, or a bucket whose
            // keys the LIKE above does not cover). Fall through to the object
            // store listing instead of returning an empty Recent (#1709).
            if !values.is_empty() {
                let items: Vec<FileListItem> = values
                    .into_iter()
                    .map(|r| {
                        let file_path = &r.file_path;
                        let relative = if file_path.starts_with(&prefix) {
                            file_path[prefix.len()..].to_string()
                        } else {
                            file_path.to_string()
                        };
                        FileListItem {
                            is_dir: false,
                            name: relative
                                .rsplit('/')
                                .next()
                                .unwrap_or(relative.as_str())
                                .to_string(),
                            path: relative,
                            size: r.file_size.unwrap_or(0) as u64,
                            modified: r.last_modified.map(|d| d.to_rfc3339()),
                            is_kb: r.file_type == "kb",
                            is_public: false,
                            bucket: None,
                            match_kind: None,
                            match_location: None,
                        }
                    })
                    .collect();
                return Ok(Json(items));
            }
        }
    }

    let keys = drive
        .list_objects(&bucket, Some(&prefix))
        .await
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to list recent: {e}"),
            )
        })?;

    let mut meta_map: HashMap<String, u64> = HashMap::new();
    if let Ok(objects) = drive
        .list_objects_with_metadata(&bucket, Some(&prefix))
        .await
    {
        for obj in objects {
            meta_map.insert(obj.key, obj.size);
        }
    }

    let mut fallback_items = build_file_list_items(&prefix, &keys, &meta_map);
    fallback_items.retain(|item| !item.is_dir);
    fallback_items.sort_by(|a, b| b.name.cmp(&a.name));
    fallback_items.truncate(50);
    Ok(Json(fallback_items))
}
pub async fn list_buckets(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ListBucketsParams>,
) -> Result<Json<Vec<BucketListItem>>, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(&state)?;

    let bucket_names = drive.list_all_buckets().await.map_err(|e| {
        err(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("Failed to list buckets: {e}"),
        )
    })?;

    // Tenant isolation (#1401): non-admins only discover buckets they are
    // entitled to — their personal user- bucket, the instance default, and
    // one {slug}.gborg per org they belong to. Previously the filter let
    // every non-.gbai bucket through, so ANY signed-in user could see and
    // then list OTHER orgs' {slug}.gborg buckets (cross-tenant leak).
    // Bypass is SUPER-admin only: the global RBAC `admin` group also holds
    // plain org admins, who must stay confined to their own tenant.
    let platform_admin = is_platform_admin(&state, &user);
    let owned: Vec<String> = if platform_admin {
        Vec::new()
    } else {
        allowed_buckets_for(&state, &user)
    };

    // Resolve the bot filter once, before the loop: an org bot lives in
    // `{slug}.gborg` and a standalone bot in `{bot}.gbai`, so guessing both
    // shapes from the name would also match a bucket that does not belong to
    // this bot. `None` means no filter, or an unresolvable bot (which matches
    // nothing rather than silently exposing every bucket).
    let bot_bucket: Option<String> = params
        .bot
        .as_deref()
        .and_then(|bot| match state.conn.get() {
            Ok(mut conn) => {
                Some(botbasic_core::utils::bot_drive_location_for_name(&mut conn, bot).bucket)
            }
            Err(e) => {
                warn!("drive: bucket filter lookup failed for bot '{bot}': {e}");
                None
            }
        });

    let items: Vec<BucketListItem> = bucket_names
        .into_iter()
        .filter(|name| {
            if !platform_admin {
                // Personal bucket, instance default, or caller's own org
                // workspace bucket only. Other tenants are invisible.
                return owned.iter().any(|a| a == name);
            }
            match (params.bot.as_deref(), &bot_bucket) {
                (Some(_), Some(bucket)) => name == bucket,
                (Some(_), None) => false,
                (None, _) => true,
            }
        })
        .map(|name| BucketListItem {
            is_gbai: name.ends_with(".gbai"),
            is_gborg: name.ends_with(".gborg"),
            name,
        })
        .collect();

    Ok(Json(items))
}
pub async fn create_bot(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateBotRequest>,
) -> Result<Json<CreateBotResponse>, (StatusCode, Json<serde_json::Value>)> {
    // Tenant isolation (#1387): only admins may provision bots, and an org
    // admin may only provision inside its own tenant (name-scoped below).
    if !is_admin_user(&user) {
        return Err(err(StatusCode::FORBIDDEN, "Administrator access required"));
    }
    let name = req.name.trim().to_lowercase();
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Invalid bot name. Use lowercase letters, numbers, and hyphens (3-50 chars).",
        ));
    }
    if name.len() < 3 || name.len() > 50 {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Bot name must be between 3 and 50 characters.",
        ));
    }

    // Resolve the target bucket from the bots table: an org-hosted bot is
    // seeded inside the org workspace bucket (`{tenant}.gborg`) under its
    // branch's `{branch}.gbai/{name}.gb…` tree, never in its own `{name}.gbai`
    // bucket — that standalone bucket would be dead weight nothing reads.
    // Falls back to the standalone layout when the bot has no row or no org yet.
    let location = match state.conn.get() {
        Ok(mut conn) => botbasic_core::utils::bot_drive_location_for_name(&mut conn, &name),
        Err(e) => {
            return Err(err(
                StatusCode::SERVICE_UNAVAILABLE,
                &format!("Database unavailable: {e}"),
            ))
        }
    };
    let bucket_name = location.bucket.clone();
    let drive = get_drive(&state)?;

    // Check if already exists — a seeded org bot shares its bucket with its
    // siblings, so the existence test is on the bot's own key prefix, not on
    // the bucket name.
    let seeded_marker = format!("{}{name}.gbdrive/.keep", location.bot_prefix);
    let existing = drive
        .list_objects(&bucket_name, Some(&seeded_marker))
        .await
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to inspect bucket: {e}"),
            )
        })?;
    if !existing.is_empty() {
        return Err(err(
            StatusCode::CONFLICT,
            &format!("Bot '{}' already exists", name),
        ));
    }

    // Create bucket (a no-op for the org workspace, which already exists)
    drive
        .create_bucket_if_not_exists(&bucket_name)
        .await
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to create bucket: {e}"),
            )
        })?;

    // Seed default folder structure with .keep marker files
    let seed_paths = [
        format!("{name}.gbdialog/.keep"),
        format!("{name}.gbkb/.keep"),
        format!("{name}.gbdrive/.keep"),
        format!("{name}.gbot/.keep"),
    ];
    for path in &seed_paths {
        let key = format!("{}{path}", location.bot_prefix);
        drive
            .put_object(&bucket_name, &key, Vec::new(), Some("text/plain"))
            .await
            .map_err(|e| {
                err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Failed to seed {key}: {e}"),
                )
            })?;
    }

    Ok(Json(CreateBotResponse {
        name: name.clone(),
        status: "created".to_string(),
    }))
}
