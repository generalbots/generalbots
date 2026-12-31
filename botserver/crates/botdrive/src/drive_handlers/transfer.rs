//! Drive transfer handlers: write (`/api/files/write`), read
//! (`/api/files/read`) and the three download variants (base64, attachment,
//! inline).
//!
//! Split from [`super::list_files`] to keep both files inside the size budget
//! (#2132). Every write goes through the shared upload policy first, and
//! inline serving is limited to passive media.

use super::*;
use botsecurity_core::content_disposition::attachment_disposition;
use botsecurity_core::upload_hostile::macro_strip::{self, MacroNotice};
use botsecurity_core::upload_policy::{self, UploadClass};

/// #2927 — Drive's shared success shape. The security notice is a catalogue
/// key plus counts, never a user-facing literal; the UI binds `message_key`.
pub(crate) fn drive_upload_response(notice: Option<MacroNotice>) -> Json<serde_json::Value> {
    let mut body = serde_json::json!({ "success": true });
    if let Some(notice) = notice {
        match serde_json::to_value(notice) {
            Ok(encoded) => {
                if let Some(map) = body.as_object_mut() {
                    map.insert("security_notices".to_string(), serde_json::json!([encoded]));
                }
            }
            Err(error) => log::error!("drive upload: notice serialization failed: {error}"),
        }
    }
    Json(body)
}

/// Local principal for single-user desktop installs (`no_security=true`).
/// Normal deployments always answer `None`, so a missing auth extension can
/// never silently become an authenticated request there.
fn desktop_local_fallback() -> Option<AuthenticatedUser> {
    let no_security = botcore::product::PRODUCT_CONFIG
        .read()
        .map(|product| product.no_security)
        .unwrap_or(false);
    no_security.then(AuthenticatedUser::desktop_local)
}

/// Bytes behind a read/download request.
///
/// `backend=local` reads the allowlisted local root; every other request goes
/// through the owner-aware resolver, which serves the caller's own tree,
/// the owner's tree for a `drive_shares` recipient, and refuses the rest
/// (#3207). Errors are 404 so a missing object and a missing grant look alike.
pub(super) async fn read_request_bytes(
    state: &AppState,
    user: &AuthenticatedUser,
    req: &DownloadFileBody,
) -> Result<Vec<u8>, (StatusCode, Json<serde_json::Value>)> {
    if crate::local_fs::is_local_backend(req.backend.as_deref(), req.bucket.as_deref()) {
        let root = crate::local_fs::requested_root(req.root.as_deref(), req.bucket.as_deref());
        return crate::local_fs::read_local_file(root, &req.path)
            .await
            .map_err(|e| err(StatusCode::NOT_FOUND, &e));
    }
    let target = resolve_read_source(
        state,
        user,
        req.bucket.as_deref(),
        &req.path,
        req.scope.as_ref(),
        req.user_id.as_deref(),
    )?;
    let drive = get_drive(state)?;
    drive
        .get_object(&target.bucket, &target.key)
        .await
        .map_err(|e| err(StatusCode::NOT_FOUND, &format!("File not found: {e}")))
}

pub async fn upload_file_to_drive(
    State(state): State<Arc<AppState>>,
    user: Option<Extension<AuthenticatedUser>>,
    headers: axum::http::HeaderMap,
    Json(req): Json<WriteFileBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    // The global auth middleware always inserts a principal, including the
    // local desktop one when `no_security=true`. The fallback below keeps the
    // endpoint itself safe if it is ever mounted without that middleware:
    // only a single-user desktop profile may write without a bearer identity.
    let user = match user {
        Some(Extension(user)) => user,
        None => match desktop_local_fallback() {
            Some(user) => user,
            None => return Err(err(StatusCode::UNAUTHORIZED, "Authentication required")),
        },
    };
    // Defence in depth: a normal deployment must never reach the write path
    // as the anonymous fallback, even if the route is accidentally made
    // public. Only the explicit local desktop principal may write token-less.
    if !user.is_authenticated() && !user.metadata.contains_key("desktop_local") {
        return Err(err(StatusCode::UNAUTHORIZED, "Authentication required"));
    }
    let drive = get_drive(&state)?;
    let scope = req.scope.unwrap_or_else(FileScope::default);
    let caller_id = get_user_id(&user);
    let mut uid = effective_uid(&state, &user, req.user_id.as_deref());
    let mut shared_bucket = None;
    // #3033 — drop-box: the write handler must honour `drive_shares` like the
    // move/trash handlers do. A caller naming another owner's tree needs an
    // explicit `write` grant covering the path; with one, the file lands in
    // the owner's bucket instead of silently falling back to the caller's own
    // tree. Without the grant the request is refused, fail closed.
    if let Some(requested) = req.user_id.as_deref() {
        if !requested.eq_ignore_ascii_case(&caller_id) && !is_platform_admin(&state, &user) {
            // #2996 — an explicit owner bucket is not in the caller's tenant
            // allow-list, so resolve it as a grant candidate instead of going
            // through `resolve_bucket` (which used to answer 403 before the
            // write grant was even consulted). The grant lookup below remains
            // the authority for the exact bucket and path.
            let owner_bucket = share_guard::shared_write_bucket(
                &scope,
                requested,
                &caller_id,
                req.bucket.as_deref(),
                &state.bucket_name,
            )
            .ok_or_else(|| err(StatusCode::BAD_REQUEST, "No bucket specified"))?;
            let mut conn = state
                .conn
                .get()
                .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, &format!("db pool: {e}")))?;
            if !share_guard::caller_may_write_shared(
                &mut conn,
                requested,
                &user,
                &owner_bucket,
                &normalize_path(&req.path),
            ) {
                return Err(err(
                    StatusCode::FORBIDDEN,
                    "This share does not allow editing",
                ));
            }
            uid = requested.to_string();
            shared_bucket = Some(owner_bucket);
        }
    }
    let bucket = match shared_bucket {
        Some(bucket) => bucket,
        None => resolve_bucket(
            &state,
            req.bucket.as_deref(),
            &scope,
            Some(uid.as_str()),
            None,
            &user,
        )?,
    };
    let prefix = resolve_scope_prefix(&scope, &uid);

    // Accept both raw text (designer/editor send the file content verbatim)
    // and base64-encoded payloads (drive uploads). Detect: a strict base64
    // decode that round-trips cleanly (ignoring padding) is treated as
    // encoded; otherwise the content is used as-is so text files never fail
    // on invalid base64.
    let data = match base64::engine::general_purpose::STANDARD.decode(&req.content) {
        Ok(decoded) if !decoded.is_empty() => {
            let re_encoded = base64::engine::general_purpose::STANDARD.encode(&decoded);
            let normalized_input = req.content.trim_end_matches('=');
            let normalized_encoded = re_encoded.trim_end_matches('=');
            if normalized_encoded == normalized_input {
                decoded
            } else {
                req.content.as_bytes().to_vec()
            }
        }
        _ => req.content.as_bytes().to_vec(),
    };

    // #2132 — every write is an upload: the bytes must agree with the
    // extension they are stored under, the filename must be safe and the size
    // must fit the endpoint budget.
    if let Err(error) = upload_policy::check_declared_length(UploadClass::Drive, &headers) {
        botlog::safe_warn!(
            "drive write refused before buffering: {}",
            error.log_detail()
        );
        return Err(upload_policy::rejection_json(&error, &headers));
    }
    // #2927 — same policy as the Office importers: strip executable parts
    // before the shared gate, validate/store the macro-free copy and report a
    // machine-readable notice. A package we cannot safely rewrite is refused
    // by `prepare_office_upload` and never reaches the write below.
    let prepared = macro_strip::prepare_office_upload(&data).map_err(|error| {
        botlog::safe_warn!(
            "drive write sanitize refused for '{}': {}",
            req.path,
            error.log_detail()
        );
        upload_policy::rejection_json(&error, &headers)
    })?;
    let macro_strip::PreparedUpload {
        bytes: prepared_bytes,
        notice,
    } = prepared;
    let effective = prepared_bytes.as_ref();
    if let Some(notice) = &notice {
        botlog::safe_warn!(
            "drive write removed {} executable part(s) before storing '{}'",
            notice.count,
            req.path
        );
    }

    let upload = match upload_policy::validate_upload(UploadClass::Drive, &req.path, "", effective)
    {
        Ok(upload) => upload,
        Err(error) => {
            botlog::safe_warn!(
                "drive write refused for '{}': {}",
                req.path,
                error.log_detail()
            );
            return Err(upload_policy::rejection_json(&error, &headers));
        }
    };
    let stored = prepared_bytes.into_owned();

    // The client name is only a hint: the stored key keeps the sanitized
    // basename and the (already normalized) parent folder.
    let normalized = normalize_path(&req.path);
    let parent = normalized
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");
    let stored_path = if parent.is_empty() {
        upload.filename.clone()
    } else {
        format!("{parent}/{}", upload.filename)
    };
    let key = scoped_key(&prefix, &stored_path);
    // GHSA-p3r3-8r4v-hmp2: bot scope must not write into another user's tree.
    if !crate::tenant_access::path_belongs_to_owner(&key, &uid) && !is_platform_admin(&state, &user)
    {
        return Err(err(StatusCode::FORBIDDEN, "Access denied for this path"));
    }
    let old_size = drive
        .get_object_metadata(&bucket, &key)
        .await
        .ok()
        .flatten()
        .map(|metadata| metadata.size)
        .unwrap_or(0);
    let (identity_user, identity_email) = crate::storage_ledger::user_identity(Some(&user));
    let reservation = crate::storage_ledger::reserve_write(
        &state.conn,
        &bucket,
        &key,
        identity_user.as_deref(),
        identity_email.as_deref(),
        None,
        stored.len() as u64,
        old_size,
    )
    .map_err(crate::storage_ledger::quota_error_response)?;
    // #2799 / GHSA-7g4m-qrx4-c49j — the overwrite below would otherwise let
    // an old public link serve the new bytes; revoke first, fail closed (500).
    if let Err(error) = revoke_links_for_key(&state, &bucket, &key) {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err(error);
    }
    // GB7-14 / #3762 — a failed history write refuses the replace; the live
    // bytes stay untouched and success is never acknowledged without it.
    let snapshot = snapshot_before_write(drive, &bucket, &key, &scope, &uid).await;
    if let Err(error) = require_previous_revision(snapshot) {
        crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
        return Err(error);
    }
    // A personal bucket may not exist yet (the local/email user id produces
    // user-<slug>, created on first use). Mirrors list_files: create on
    // NoSuchBucket and retry once instead of failing the upload (#1709).
    let mut created = false;
    loop {
        match drive.put_object(&bucket, &key, stored.clone(), None).await {
            Ok(()) => {
                crate::storage_ledger::commit_write_best_effort(&state.conn, &reservation);
                invalidate_quota();
                break;
            }
            Err(e) if !created && e.contains("NoSuchBucket") => {
                if let Err(e) = drive.create_bucket_if_not_exists(&bucket).await {
                    log::warn!("Failed to create bucket '{bucket}' on upload retry: {e}");
                }
                created = true;
            }
            Err(e) => {
                crate::storage_ledger::abort_write_best_effort(&state.conn, &reservation);
                return Err(err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &format!("Upload failed: {e}"),
                ))
            }
        }
    }

    botlog::safe_info!("File uploaded: {key} to bucket {bucket}");
    Ok(drive_upload_response(notice))
}
/// `POST /api/files/read` — returns a file's content as raw text (`{content}`)
/// for the designer/editor apps. Mirrors `download_file` but returns plain
/// UTF-8 text instead of base64 so BASIC sources render directly.
pub async fn read_file(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<DownloadFileBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let data = read_request_bytes(&state, &user, &req).await?;

    let content = String::from_utf8_lossy(&data).to_string();
    Ok(Json(serde_json::json!({ "content": content })))
}
pub async fn download_file(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<DownloadFileBody>,
) -> Result<Json<DownloadFileResponse>, (StatusCode, Json<serde_json::Value>)> {
    let data = read_request_bytes(&state, &user, &req).await?;

    let content = base64::engine::general_purpose::STANDARD.encode(&data);
    let file_name = req
        .path
        .rsplit('/')
        .next()
        .unwrap_or("download")
        .to_string();

    Ok(Json(DownloadFileResponse { content, file_name }))
}
pub async fn download_file_binary(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<DownloadFileBody>,
) -> Result<axum::response::Response, (StatusCode, Json<serde_json::Value>)> {
    let data = read_request_bytes(&state, &user, &req).await?;

    let file_name = req
        .path
        .rsplit('/')
        .next()
        .unwrap_or("download")
        .to_string();
    let mime = guess_mime(&file_name);

    use axum::response::IntoResponse;
    let headers = [
        (axum::http::header::CONTENT_TYPE, mime.to_string()),
        (
            axum::http::header::CONTENT_DISPOSITION,
            attachment_disposition(&file_name),
        ),
        (axum::http::header::CONTENT_LENGTH, data.len().to_string()),
        (
            axum::http::header::X_CONTENT_TYPE_OPTIONS,
            "nosniff".to_string(),
        ),
    ];
    Ok((headers, data).into_response())
}

/// #1306 — raw file bytes served INLINE (no Content-Disposition attachment),
/// so apps like the Photo Editor can load Drive images into a canvas with
/// `fetch` + `createObjectURL` instead of base64 round-trips.
pub async fn download_file_inline(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<DownloadFileBody>,
) -> Result<axum::response::Response, (StatusCode, Json<serde_json::Value>)> {
    let data = read_request_bytes(&state, &user, &req).await?;

    let file_name = req
        .path
        .rsplit('/')
        .next()
        .unwrap_or("download")
        .to_string();
    let mime = guess_mime(&file_name);

    // #2132 — inline serving is only safe for types the browser renders as
    // passive media. HTML, SVG and scripts are downgraded to an opaque
    // attachment so an upload can never execute on the suite origin.
    let inline_ok = matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "application/pdf"
    );
    let content_type = if inline_ok {
        mime
    } else {
        "application/octet-stream"
    };

    let mut response = axum::response::Response::new(axum::body::Body::from(data));
    let headers = response.headers_mut();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_static(content_type),
    );
    headers.insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    headers.insert(
        axum::http::header::X_CONTENT_TYPE_OPTIONS,
        axum::http::HeaderValue::from_static("nosniff"),
    );
    if !inline_ok {
        if let Ok(value) = axum::http::HeaderValue::from_str(&attachment_disposition(&file_name)) {
            headers.insert(axum::http::header::CONTENT_DISPOSITION, value);
        }
    }
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tenant_access::path_belongs_to_owner;

    #[test]
    fn drive_response_omits_notices_for_a_clean_upload() {
        let Json(value) = drive_upload_response(None);
        assert_eq!(value["success"], true);
        assert!(value.get("security_notices").is_none());
    }

    #[test]
    fn drive_response_carries_only_catalogue_keys() {
        let notice = MacroNotice {
            code: "file-macros-removed",
            message_key: "file-macros-removed",
            count: 1,
            parts: vec!["ppt/vbaproject.bin".to_string()],
        };
        let Json(value) = drive_upload_response(Some(notice));
        assert_eq!(value["success"], true);
        assert!(
            value.get("security_notices").is_some(),
            "a sanitized upload must carry a notice"
        );
        if let Some(notices) = value["security_notices"].as_array() {
            assert_eq!(notices.len(), 1);
            assert_eq!(notices[0]["code"], "file-macros-removed");
            assert_eq!(notices[0]["message_key"], "file-macros-removed");
            assert_eq!(notices[0]["count"], 1);
            assert_eq!(notices[0]["parts"][0], "ppt/vbaproject.bin");
        }
    }

    const OWNER: &str = "6f1c2f9e-0000-4000-8000-000000000001";
    const OTHER: &str = "6f1c2f9e-0000-4000-8000-000000000002";

    /// GHSA-p3r3-8r4v-hmp2 — exactly the key `upload_file_to_drive` hands to
    /// `path_belongs_to_owner`: the scope prefix joined to the stored path
    /// (normalized parent folder plus sanitized basename). With a clean
    /// basename the stored path equals the normalized request, so calling this
    /// with the raw request yields the same guarded key.
    fn upload_key(scope: &FileScope, owner: &str, requested: &str) -> String {
        scoped_key(&resolve_scope_prefix(scope, owner), requested)
    }

    #[test]
    fn upload_key_under_the_callers_users_prefix_is_accepted() {
        let key = upload_key(&FileScope::User, OWNER, "docs/report.docx");
        assert_eq!(key, format!("users/{OWNER}/docs/report.docx"));
        assert!(path_belongs_to_owner(&key, OWNER));
    }

    #[test]
    fn upload_key_under_another_users_prefix_is_rejected() {
        let path = format!("users/{OTHER}/docs/report.docx");
        let key = upload_key(&FileScope::Bot, OWNER, &path);
        assert_eq!(key, path);
        assert!(!path_belongs_to_owner(&key, OWNER));
    }

    #[test]
    fn bot_scope_upload_key_inside_the_callers_users_prefix_is_accepted() {
        for path in [
            format!("users/{OWNER}/docs/report.docx"),
            format!("/users/{OWNER}/docs/report.docx"),
            "main.gbai/acme.gbdrive/budget.xlsx".to_string(),
        ] {
            let key = upload_key(&FileScope::Bot, OWNER, &path);
            assert!(
                path_belongs_to_owner(&key, OWNER),
                "path={path:?} key={key:?}"
            );
        }
    }

    #[test]
    fn upload_traversal_cannot_promote_a_foreign_owner_to_the_caller() {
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
            let key = upload_key(&FileScope::Bot, OWNER, &path);
            assert!(
                !path_belongs_to_owner(&key, OWNER),
                "path={path:?} key={key:?}"
            );
        }
        // Traversal written inside the caller's user scope is contained in the
        // caller's prefix instead of retargeting the other owner.
        let contained = upload_key(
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
