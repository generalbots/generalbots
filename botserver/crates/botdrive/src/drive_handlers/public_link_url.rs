use super::*;
use botsecurity_core::content_disposition::{attachment_disposition, inline_disposition};

/// Absolute URL when the installation declares a public base, otherwise the
/// path-relative link this API has always returned. Token minting, expiry and
/// revocation are untouched (#1863).
pub(super) fn public_link_url(token: &str) -> String {
    let path = format!("/api/files/public/{token}");
    match botcore::product::get_public_base_url() {
        Some(base) => format!("{base}{path}"),
        None => path,
    }
}
pub(super) fn format_link_time(dt: Option<chrono::DateTime<chrono::Utc>>) -> Option<String> {
    dt.map(|d| d.to_rfc3339())
}
pub(super) struct MintedPublicLink {
    pub token: String,
    pub url: String,
    pub expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// Row selected for revoke-by-file (#2797). The bucket is read from the stored
/// link record, never from the request, so revocation hits the bucket where the
/// link was actually minted.
#[derive(diesel::QueryableByName)]
struct RevokeTarget {
    #[diesel(sql_type = Text)]
    bucket: String,
    #[diesel(sql_type = Text)]
    share_token: String,
}

/// #2797 — pure bucket resolution for revoke-by-file. The link record is the
/// authoritative source: creation stores the bucket resolved from the caller's
/// scope (the personal `user-<uid>` bucket under the default User scope). A
/// blank stored bucket fails closed instead of falling back to a client param
/// or the hardcoded workspace default.
pub(super) fn revoke_bucket_from_record(record_bucket: &str) -> Option<&str> {
    let bucket = record_bucket.trim();
    (!bucket.is_empty()).then_some(bucket)
}

/// Mints a revocable public link for one file after checking that it exists in
/// the caller's scope. Shared by the link endpoint and the email share flow.
pub(super) async fn mint_public_link(
    state: &Arc<AppState>,
    uid: &str,
    bucket: &str,
    scope: &FileScope,
    prefix: &str,
    path: &str,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
) -> Result<MintedPublicLink, (StatusCode, Json<serde_json::Value>)> {
    let drive = get_drive(state)?;
    let path = normalize_path(path);
    if path.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "path is required"));
    }
    if path.ends_with('/') {
        return Err(err(
            StatusCode::BAD_REQUEST,
            "Public links are only available for files",
        ));
    }
    // Listings under a user scope already return the scope prefix in `path`
    // (`users/<id>/file`), while uploads send it relative. Accept both shapes
    // instead of doubling the prefix and reporting a false "File not found".
    let key = if prefix.is_empty() || path.starts_with(prefix) {
        path.clone()
    } else {
        format!("{prefix}{path}")
    };

    // GHSA-p3r3-8r4v-hmp2: the object must belong to the caller before a
    // public link can be minted; `scope=bot` is not proof of ownership.
    if !crate::tenant_access::path_belongs_to_owner(&key, &uid) {
        return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
    }
    // The file must exist and belong to the caller before a link is minted.
    drive
        .get_object(bucket, &key)
        .await
        .map_err(|_| err(StatusCode::NOT_FOUND, "File not found"))?;

    let token = uuid::Uuid::new_v4().simple().to_string();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    let inserted = diesel::sql_query(
        "INSERT INTO drive_public_links (owner_id, bucket, path, key, scope, share_token, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind::<Text, _>(uid)
    .bind::<Text, _>(bucket)
    .bind::<Text, _>(&path)
    .bind::<Text, _>(&key)
    .bind::<Text, _>(scope_label(scope))
    .bind::<Text, _>(&token)
    .bind::<Nullable<Timestamptz>, _>(expires_at)
    .execute(&mut conn)
    .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("Failed to create link: {e}")))?;

    if inserted == 0 {
        return Err(err(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to create link",
        ));
    }

    botlog::safe_info!("Public link created for {path} in {bucket} by {uid}");
    Ok(MintedPublicLink {
        token: token.clone(),
        url: public_link_url(&token),
        expires_at,
    })
}

/// `POST /api/files/share-link` — create a revocable public link for a file.
pub async fn create_public_link(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreatePublicLinkBody>,
) -> Result<Json<CreatePublicLinkResponse>, (StatusCode, Json<serde_json::Value>)> {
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
    let expires_at = match req.expires_at.as_deref() {
        None | Some("") => None,
        Some(s) => match chrono::DateTime::parse_from_rfc3339(s) {
            Ok(dt) => Some(dt.with_timezone(&chrono::Utc)),
            Err(_) => return Err(err(StatusCode::BAD_REQUEST, "expires_at must be RFC3339")),
        },
    };
    let minted = mint_public_link(
        &state, &uid, &bucket, &scope, &prefix, &req.path, expires_at,
    )
    .await?;
    Ok(Json(CreatePublicLinkResponse {
        token: minted.token,
        url: minted.url,
        created_at: chrono::Utc::now().to_rfc3339(),
        expires_at: format_link_time(minted.expires_at),
    }))
}
pub(super) fn scope_label(scope: &FileScope) -> &'static str {
    match scope {
        FileScope::User => "user",
        FileScope::Bot => "bot",
    }
}
/// `GET /api/files/share-links` — list the caller's public links (optionally
/// for one file, so the UI can show "copy" instead of "create").
pub async fn list_public_links(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ListPublicLinksParams>,
) -> Result<Json<Vec<PublicLinkItem>>, (StatusCode, Json<serde_json::Value>)> {
    let uid = effective_uid(&state, &user, params.user_id.as_deref());
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    let path_filter = params.path.as_deref().unwrap_or("").trim();
    let rows = if path_filter.is_empty() {
        match diesel::sql_query(
            "SELECT bucket, key, path, share_token, created_at, expires_at, revoked \
             FROM drive_public_links WHERE owner_id = $1 ORDER BY created_at DESC",
        )
        .bind::<Text, _>(&uid)
        .load::<PublicLinkRow>(&mut conn)
        {
            Ok(rows) => rows,
            Err(e) => {
                log::warn!("Failed to list public links: {:?}", e);
                Vec::new()
            }
        }
    } else {
        match diesel::sql_query(
            "SELECT bucket, key, path, share_token, created_at, expires_at, revoked \
             FROM drive_public_links WHERE owner_id = $1 AND path = $2 ORDER BY created_at DESC",
        )
        .bind::<Text, _>(&uid)
        .bind::<Text, _>(path_filter)
        .load::<PublicLinkRow>(&mut conn)
        {
            Ok(rows) => rows,
            Err(e) => {
                log::warn!("Failed to list public links by path: {:?}", e);
                Vec::new()
            }
        }
    };

    let items: Vec<PublicLinkItem> = rows
        .into_iter()
        .map(|r| PublicLinkItem {
            url: public_link_url(&r.share_token),
            token: r.share_token,
            bucket: r.bucket,
            path: r.path,
            created_at: format_link_time(r.created_at).unwrap_or_else(String::new),
            expires_at: format_link_time(r.expires_at),
            revoked: r.revoked,
        })
        .collect();

    Ok(Json(items))
}
/// `POST /api/files/revoke-link` — revoke by token, or by file (path scoped to
/// the caller; the bucket comes from the stored link record). Revoked links
/// keep their row (audit trail) but stop resolving immediately.
pub async fn revoke_public_link(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<RevokePublicLinkBody>,
) -> Result<Json<SuccessResponse>, (StatusCode, Json<serde_json::Value>)> {
    let uid = effective_uid(&state, &user, req.user_id.as_deref());
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    let changed = if let Some(token) = req.token.as_deref().filter(|t| !t.is_empty()) {
        diesel::sql_query(
            "UPDATE drive_public_links SET revoked = TRUE \
             WHERE share_token = $1 AND owner_id = $2",
        )
        .bind::<Text, _>(token)
        .bind::<Text, _>(&uid)
        .execute(&mut conn)
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to revoke link: {e}"),
            )
        })?
    } else if let Some(path) = req.path.as_deref().filter(|p| !p.is_empty()) {
        // #2797 — creation stores the bucket resolved from the caller's scope
        // (personal `user-<uid>` under default User scope); this branch used
        // `req.bucket`/workspace bucket with a raw path, matched 0 rows and
        // left the link live. Use each record's bucket + normalized path.
        let path = normalize_path(path);
        let targets = diesel::sql_query(
            "SELECT bucket, share_token FROM drive_public_links \
             WHERE owner_id = $1 AND path = $2 AND revoked = FALSE",
        )
        .bind::<Text, _>(&uid)
        .bind::<Text, _>(&path)
        .load::<RevokeTarget>(&mut conn)
        .map_err(|e| {
            err(
                StatusCode::INTERNAL_SERVER_ERROR,
                &format!("Failed to revoke link: {e}"),
            )
        })?;

        let mut changed = 0;
        for target in targets {
            match revoke_bucket_from_record(&target.bucket) {
                Some(bucket) => {
                    changed += diesel::sql_query(
                        "UPDATE drive_public_links SET revoked = TRUE \
                         WHERE share_token = $1 AND owner_id = $2 AND bucket = $3 \
                         AND revoked = FALSE",
                    )
                    .bind::<Text, _>(&target.share_token)
                    .bind::<Text, _>(&uid)
                    .bind::<Text, _>(bucket)
                    .execute(&mut conn)
                    .map_err(|e| {
                        err(
                            StatusCode::INTERNAL_SERVER_ERROR,
                            &format!("Failed to revoke link: {e}"),
                        )
                    })?;
                }
                None => continue, // fail closed: never guess a bucket
            }
        }
        changed
    } else {
        return Err(err(StatusCode::BAD_REQUEST, "token or path is required"));
    };

    if changed == 0 {
        return Err(err(StatusCode::NOT_FOUND, "No matching public link"));
    }

    botlog::safe_info!("Public link revoked by {uid}");
    Ok(Json(SuccessResponse { success: true }))
}
/// `GET /api/files/public/{token}` — anonymous download of a shared file.
/// Registered on the anonymous-path allowlist; safe because access is
/// token-only and the token is captured at creation time.
pub async fn public_link_download(
    State(state): State<Arc<AppState>>,
    Path(token): Path<String>,
) -> Result<axum::response::Response, (StatusCode, Json<serde_json::Value>)> {
    let token = token.trim().to_lowercase();
    if token.is_empty() || token.len() > 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(err(StatusCode::NOT_FOUND, "Link not found"));
    }

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;

    let rows = diesel::sql_query(
        "SELECT bucket, key, path, share_token, created_at, expires_at, revoked \
         FROM drive_public_links WHERE share_token = $1",
    )
    .bind::<Text, _>(&token)
    .load::<PublicLinkRow>(&mut conn)
    .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db error: {e}")))?;

    let row = match rows.into_iter().next() {
        Some(r) => r,
        None => return Err(err(StatusCode::NOT_FOUND, "Link not found")),
    };

    // Revoked and expired links are indistinguishable from unknown links.
    if row.revoked {
        return Err(err(StatusCode::NOT_FOUND, "Link not found"));
    }
    if let Some(expires) = row.expires_at {
        if expires < chrono::Utc::now() {
            return Err(err(StatusCode::NOT_FOUND, "Link not found"));
        }
    }

    let drive = get_drive(&state)?;
    let data = drive
        .get_object(&row.bucket, &row.key)
        .await
        .map_err(|_| err(StatusCode::NOT_FOUND, "Link not found"))?;

    let file_name = row
        .path
        .rsplit('/')
        .next()
        .unwrap_or("download")
        .to_string();
    let mime = guess_mime(&file_name);

    use axum::response::IntoResponse;
    // #2147 — an image served as `attachment` cannot be shown inline by the
    // chat: the reader would get a download prompt where the front page should
    // be. Images from a share link render in place; everything else keeps the
    // download disposition the Drive UI expects.
    // #2843 — `file_name` comes from the stored `row.path`; build the header
    // through the shared sanitizer so a quote/backslash/CRLF in an object name
    // cannot break out of the quoted parameter or inject header lines.
    let disposition = if mime.starts_with("image/") {
        inline_disposition(&file_name)
    } else {
        attachment_disposition(&file_name)
    };
    let headers = [
        (axum::http::header::CONTENT_TYPE, mime.to_string()),
        (axum::http::header::CONTENT_DISPOSITION, disposition),
        (axum::http::header::CONTENT_LENGTH, data.len().to_string()),
        (
            axum::http::header::CACHE_CONTROL,
            "private, no-store".to_string(),
        ),
        (
            axum::http::header::X_CONTENT_TYPE_OPTIONS,
            "nosniff".to_string(),
        ),
    ];
    Ok((headers, data).into_response())
}

/// #2799 — links resolve bytes by `(bucket, key)` alone, so every write or
/// removal of that key must revoke its links. Pure predicate (unit-tested
/// offline): a folder mutation also invalidates links to its descendants.
/// Component matching avoids SQL `LIKE` wildcards in object names.
pub(super) fn mutation_invalidates_link(
    link_bucket: &str,
    link_key: &str,
    op_bucket: &str,
    op_key: &str,
) -> bool {
    if link_bucket != op_bucket {
        return false;
    }
    let op_root = op_key.trim_end_matches('/');
    link_key == op_root
        || link_key
            .strip_prefix(op_root)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Message returned to every caller when revocation fails: the write must be
/// aborted, and the reason never names the object.
const REVOKE_FAILED: &str = "Failed to revoke public links for changed object";

/// Revoke links bound to `key` before the object changes: a DB failure aborts
/// the mutation instead of leaving a live link over different bytes. The read
/// and all revocations share one transaction (partial failure rolls back).
pub fn revoke_links_for_key(
    state: &Arc<AppState>,
    bucket: &str,
    key: &str,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    revoke_links_for_pool(&state.conn, bucket, key)
        .map_err(|_| err(StatusCode::INTERNAL_SERVER_ERROR, REVOKE_FAILED))
}

/// Same fail-closed revocation for callers that hold the process pool but never
/// an [`AppState`] — the office save-backs (`botdocs`, `botsheet`, `botslides`)
/// own their state in feature crates. Returning the error is what keeps a
/// failed revocation from being followed by the write; object keys are never
/// logged.
pub fn revoke_links_for_pool(
    pool: &botlib::db_pool::DbPool,
    bucket: &str,
    key: &str,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| {
        botlog::safe_error!("public link revoke failed: connection pool unavailable: {e}");
        REVOKE_FAILED.to_string()
    })?;

    let outcome: Result<Vec<PublicLinkRow>, diesel::result::Error> = conn.transaction(|tx| {
        let rows = diesel::sql_query(
            "SELECT bucket, key, path, share_token, created_at, expires_at, revoked \
             FROM drive_public_links WHERE bucket = $1 AND revoked = FALSE",
        )
        .bind::<Text, _>(bucket)
        .load::<PublicLinkRow>(tx)?;
        for row in &rows {
            if mutation_invalidates_link(&row.bucket, &row.key, bucket, key) {
                diesel::sql_query(
                    "UPDATE drive_public_links SET revoked = TRUE WHERE share_token = $1",
                )
                .bind::<Text, _>(&row.share_token)
                .execute(tx)?;
            }
        }
        Ok(rows)
    });
    outcome.map_err(|e| {
        botlog::safe_error!("public link revoke failed: {e}");
        REVOKE_FAILED.to_string()
    })?;
    Ok(())
}

/// #3032 — a share is bound to the object's key, so a rename/move must carry
/// the recipient's row with it. Best-effort: a bookkeeping failure must never
/// roll back an already-completed file move.
pub(super) fn sync_share_paths(
    state: &Arc<AppState>,
    from_bucket: &str,
    to_bucket: &str,
    from_key: &str,
    to_key: &str,
) {
    match state.conn.get() {
        Ok(mut conn) => {
            if let Err(e) = diesel::sql_query(
                "UPDATE drive_shares SET bucket = $1, path = $2 WHERE bucket = $3 AND path = $4",
            )
            .bind::<diesel::sql_types::Text, _>(to_bucket)
            .bind::<diesel::sql_types::Text, _>(to_key)
            .bind::<diesel::sql_types::Text, _>(from_bucket)
            .bind::<diesel::sql_types::Text, _>(from_key)
            .execute(&mut conn)
            {
                log::warn!("drive: share path sync failed for {from_bucket}/{from_key}: {e}");
            }
        }
        Err(e) => log::warn!("drive: share path sync pool error: {e}"),
    }
}

/// #3032 — deleting an object removes the shares pointing at it, so a
/// recipient's Shared tab drops the row instead of offering a dead Open button.
pub(super) fn remove_shares_for_key(state: &Arc<AppState>, bucket: &str, key: &str) {
    match state.conn.get() {
        Ok(mut conn) => {
            if let Err(e) =
                diesel::sql_query("DELETE FROM drive_shares WHERE bucket = $1 AND path = $2")
                    .bind::<diesel::sql_types::Text, _>(bucket)
                    .bind::<diesel::sql_types::Text, _>(key)
                    .execute(&mut conn)
            {
                log::warn!("drive: share cleanup failed for {bucket}/{key}: {e}");
            }
        }
        Err(e) => log::warn!("drive: share cleanup pool error: {e}"),
    }
}
