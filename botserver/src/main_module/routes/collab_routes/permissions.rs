use super::*;

pub(crate) fn owner_or_admin(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    resource_type: &str,
    resource_id: &str,
) -> bool {
    user.is_admin() || user.is_super_admin() || is_owner(conn, user, resource_type, resource_id)
}

/// `GET /api/collab/permissions?resource_type=&resource_id=` — list grants.
/// Owner (or admin) only.
pub async fn list_permissions(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<PermissionsQuery>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<Vec<PermissionItem>>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !owner_or_admin(&mut conn, &user, &params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }
    let rows = diesel::sql_query(
        "SELECT grantee_type, grantee_id, role FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2 ORDER BY created_at ASC",
    )
    .bind::<Text, _>(&params.resource_type)
    .bind::<Text, _>(&params.resource_id)
    .load::<PermissionRow>(&mut conn)
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(
        rows.into_iter()
            .map(|r| PermissionItem {
                grantee_type: r.grantee_type,
                grantee_id: r.grantee_id,
                role: r.role,
            })
            .collect(),
    ))
}

/// `POST /api/collab/permissions` — add/update a grant. The first sharer of a
/// resource becomes its owner; only the owner (or admin) may grant afterwards.
pub async fn grant_permission(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(req): Json<GrantBody>,
) -> Result<Json<PermissionItem>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    if !valid_grantee_type(&req.grantee_type) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-grantee-type",
        ));
    }
    if !valid_editable_role(&req.role) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-role",
        ));
    }
    let grantee = req.grantee_id.trim().to_string();
    if grantee.is_empty() || grantee.len() > 255 {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-grantee-id",
        ));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !ensure_owner(&mut conn, &user, &req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    diesel::sql_query(
        "INSERT INTO resource_permissions \
         (resource_type, resource_id, grantee_type, grantee_id, role) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (resource_type, resource_id, grantee_type, grantee_id) \
         DO UPDATE SET role = $5, updated_at = NOW()",
    )
    .bind::<Text, _>(&req.resource_type)
    .bind::<Text, _>(&req.resource_id)
    .bind::<Text, _>(&req.grantee_type)
    .bind::<Text, _>(&grantee)
    .bind::<Text, _>(&req.role)
    .execute(&mut conn)
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    record_activity(
        &mut conn,
        &collab_user_id(&user),
        &collab_user_name(&user),
        &req.resource_type,
        &req.resource_id,
        "share",
        &serde_json::json!({ "grantee": grantee, "role": req.role }),
    );

    Ok(Json(PermissionItem {
        grantee_type: req.grantee_type,
        grantee_id: grantee,
        role: req.role,
    }))
}

/// `DELETE /api/collab/permissions` — revoke a grant (owner only; the owner
/// grant itself is not revocable here — use transfer).
pub async fn revoke_permission(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(req): Json<RevokeBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    let grantee = req.grantee_id.trim().to_string();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    if !owner_or_admin(&mut conn, &user, &req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    let changed = diesel::sql_query(
        "DELETE FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2 AND grantee_type = $3 AND grantee_id = $4 \
           AND NOT (grantee_type = 'user' AND role = 'owner')",
    )
    .bind::<Text, _>(&req.resource_type)
    .bind::<Text, _>(&req.resource_id)
    .bind::<Text, _>(&req.grantee_type)
    .bind::<Text, _>(&grantee)
    .execute(&mut conn)
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    if changed == 0 {
        return Err(err(
            locale,
            StatusCode::NOT_FOUND,
            "error-collab-grant-not-found",
        ));
    }
    record_activity(
        &mut conn,
        &collab_user_id(&user),
        &collab_user_name(&user),
        &req.resource_type,
        &req.resource_id,
        "share",
        &serde_json::json!({ "revoked": grantee }),
    );
    Ok(Json(serde_json::json!({ "success": true })))
}

/// `POST /api/collab/permissions/transfer` now lives in [`super::transfer`]:
/// #2452 requires the target to be resolved against the local `users` table
/// instead of trusting a caller-supplied string, and the pure validation and
/// authorization rules are unit-tested there.

/// `GET /api/collab/permissions/me?resource_type=&resource_id=` — the caller's
/// effective role (or null when they have no access). Docs/Slides use this to
/// gate the editor into read-only mode for viewers.
pub async fn my_role(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<PermissionsQuery>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    let role = effective_role(&mut conn, &user, &params.resource_type, &params.resource_id);
    Ok(Json(serde_json::json!({
        "role": role,
        "user_id": collab_user_id(&user),
    })))
}
