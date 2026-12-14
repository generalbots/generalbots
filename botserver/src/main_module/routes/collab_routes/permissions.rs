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
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    // #3371 — grantee kind and role are tokens, not free text. Canonicalize the
    // casing at the HTTP boundary so "User"/"Editor" and "user"/"editor" name
    // the same grant instead of failing validation or storing two idioms.
    let grantee_type = req.grantee_type.trim().to_ascii_lowercase();
    let role = req.role.trim().to_ascii_lowercase();
    if !sanitize_resource(&req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    if !valid_grantee_type(&grantee_type) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-grantee-type",
        ));
    }
    if !valid_editable_role(&role) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-role",
        ));
    }
    let is_user_grant = grantee_type == "user";
    let raw_grantee = req.grantee_id.trim();
    if raw_grantee.is_empty() || raw_grantee.len() > 255 {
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

    // #3371 — a person grant names a real account, not free text. The address
    // is trimmed/lowercased, validated and resolved against `users` (same
    // workspace only); an unknown or foreign target is refused before the row
    // exists, so no grant can point at nobody.
    let recipient = if is_user_grant {
        let email = match normalize_grantee_email(raw_grantee) {
            Some(email) => email,
            None => {
                return Err(err(
                    locale,
                    StatusCode::BAD_REQUEST,
                    "error-collab-invalid-grantee-id",
                ))
            }
        };
        match resolve_share_recipient(&mut conn, &email, user.organization_id)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
        {
            RecipientResolution::Found(recipient) => Some(recipient),
            RecipientResolution::NotFound => {
                warn!("collab grant refused: unknown recipient");
                return Err(err(
                    locale,
                    StatusCode::NOT_FOUND,
                    "error-collab-unknown-recipient",
                ));
            }
            RecipientResolution::OutsideWorkspace => {
                warn!("collab grant refused: recipient outside the caller's workspace");
                return Err(err(
                    locale,
                    StatusCode::FORBIDDEN,
                    "error-collab-recipient-outside-workspace",
                ));
            }
        }
    } else {
        None
    };
    // Domain grants are case-insensitive identifiers too; group ids are kept
    // verbatim because a directory group name may be meaningful as written.
    let grantee = match recipient.as_ref() {
        Some(recipient) => recipient.email.clone(),
        None => {
            if grantee_type == "domain" {
                raw_grantee.to_ascii_lowercase()
            } else {
                raw_grantee.to_string()
            }
        }
    };

    diesel::sql_query(
        "INSERT INTO resource_permissions \
         (resource_type, resource_id, grantee_type, grantee_id, role) \
         VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (resource_type, resource_id, grantee_type, grantee_id) \
         DO UPDATE SET role = $5, updated_at = NOW()",
    )
    .bind::<Text, _>(&req.resource_type)
    .bind::<Text, _>(&req.resource_id)
    .bind::<Text, _>(&grantee_type)
    .bind::<Text, _>(&grantee)
    .bind::<Text, _>(&role)
    .execute(&mut conn)
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let actor_id = collab_user_id(&user);
    let actor_name = collab_user_name(&user);
    record_activity(
        &mut conn,
        &actor_id,
        &actor_name,
        &req.resource_type,
        &req.resource_id,
        "share",
        &serde_json::json!({ "grantee": &grantee, "role": &role }),
    );

    // #3370 — tell the recipient. A repeat share of the same resource is a
    // no-op at the notification layer (unique index), so nobody is notified
    // twice; the response below states what actually happened.
    let mut delivery = None;
    let mut pending_email = None;
    if let Some(recipient) = recipient.as_ref() {
        let self_share =
            recipient.user_id == user.user_id || recipient.email.eq_ignore_ascii_case(&actor_id);
        if self_share {
            delivery = Some(ShareDelivery::self_share());
        } else {
            let notice = ShareNotice {
                actor_id: &actor_id,
                actor_name: &actor_name,
                resource_type: &req.resource_type,
                resource_id: &req.resource_id,
                role: &role,
                org_id: user.organization_id,
            };
            match insert_share_notification(&mut conn, recipient, &notice) {
                Ok(true) => {
                    #[cfg(any(feature = "mail", feature = "digest"))]
                    let (email_status, pending) = plan_share_email(&mut conn, recipient, &notice);
                    #[cfg(not(any(feature = "mail", feature = "digest")))]
                    let (email_status, pending): (&'static str, Option<PendingEmail>) =
                        ("not-configured", None);
                    pending_email = pending;
                    delivery = Some(ShareDelivery {
                        in_app: "created",
                        email: email_status,
                    });
                }
                Ok(false) => {
                    delivery = Some(ShareDelivery {
                        in_app: "duplicate",
                        email: "duplicate",
                    });
                }
                Err(error) => {
                    warn!("share notification insert failed: {error}");
                    delivery = Some(ShareDelivery::failed());
                }
            }
        }
    }
    drop(conn);

    // The transport call runs after the request connection is released. A
    // failure downgrades only the reported email status; it never claims the
    // mail was sent and never rolls back the grant.
    if let (Some(recipient), Some(mut status)) = (recipient.as_ref(), delivery.take()) {
        status.email = finish_share_email(
            state.conn.clone(),
            pending_email,
            recipient.user_id,
            grantee_type.clone(),
            req.resource_type.clone(),
            req.resource_id.clone(),
            status.email,
        )
        .await;
        delivery = Some(status);
    }

    let mut body = serde_json::json!({
        "grantee_type": grantee_type,
        "grantee_id": grantee,
        "role": role,
    });
    if let Some(delivery) = delivery {
        body["notification"] = delivery.to_json();
    }
    Ok(Json(body))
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
    let grantee_type = req.grantee_type.trim().to_ascii_lowercase();
    if !sanitize_resource(&req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    if !valid_grantee_type(&grantee_type) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-grantee-type",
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

    // #3371 — revoke is case-insensitive like the grant: a recipient stored
    // as `User2@Example.com` must still be removable from the dialog, which
    // sends back the id it was listed with.
    let changed = diesel::sql_query(
        "DELETE FROM resource_permissions \
         WHERE resource_type = $1 AND resource_id = $2 \
           AND lower(btrim(grantee_type)) = $3 \
           AND lower(btrim(grantee_id)) = lower(btrim($4)) \
           AND NOT (lower(btrim(grantee_type)) = 'user' AND lower(btrim(role)) = 'owner')",
    )
    .bind::<Text, _>(&req.resource_type)
    .bind::<Text, _>(&req.resource_id)
    .bind::<Text, _>(&grantee_type)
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
