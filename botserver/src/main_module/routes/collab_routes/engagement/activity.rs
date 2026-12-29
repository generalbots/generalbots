use super::super::*;
use axum::extract::ConnectInfo;
use std::net::SocketAddr;

/// `GET /api/activity?resource_type=&resource_id=&limit=&before=` — audit
/// timeline for a resource, newest first, cursor-paginated on `created_at`.
pub async fn list_activity(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<ActivityQuery>,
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
    let limit = params.limit.unwrap_or(50).clamp(1, 200);
    let before = params
        .before
        .as_deref()
        .map(|s| chrono::DateTime::parse_from_rfc3339(s).map(|d| d.with_timezone(&chrono::Utc)))
        .transpose()
        .map_err(|_| {
            err(
                locale,
                StatusCode::BAD_REQUEST,
                "error-collab-invalid-cursor",
            )
        })?;

    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    // #4853 — Slides exposes only aggregate counts to the deck owner. Raw
    // activity rows (actor/payload/IP), unrelated admins and viewers never
    // receive the timeline through this endpoint.
    if params.resource_type == "slides" {
        if !slides_owner_only(&mut conn, &user, &params.resource_id) {
            return Err(err(
                locale,
                StatusCode::FORBIDDEN,
                "error-collab-owner-only",
            ));
        }
        #[cfg(feature = "slides")]
        {
            let owner_hint = user.user_id.to_string();
            let payload = botslides::analytics::summary::aggregate_for_deck(
                &mut conn,
                &params.resource_id,
                &owner_hint,
                None,
            );
            return Ok(Json(payload));
        }
        #[cfg(not(feature = "slides"))]
        {
            return Err(err(
                locale,
                StatusCode::FORBIDDEN,
                "error-collab-owner-only",
            ));
        }
    }
    // #2768 — the audit timeline can contain sensitive payloads; never expose
    // it for a resource the caller cannot access.
    if !has_collab_access(&mut conn, &user, &params.resource_type, &params.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    // A NULL `before` means "start from the newest"; the single 4-bind query
    // keeps both cases type-compatible with diesel.
    // #2452 criterion 4 — `ip` is nullable because rows written before the
    // migration (and requests with no resolvable address) have no caller IP.
    let rows = diesel::sql_query(
        "SELECT id::text, actor_id, actor_name, action, payload, ip, created_at \
         FROM collab_activity \
         WHERE resource_type = $1 AND resource_id = $2 \
           AND ($3::timestamptz IS NULL OR created_at < $3) \
         ORDER BY created_at DESC LIMIT $4",
    )
    .bind::<Text, _>(&params.resource_type)
    .bind::<Text, _>(&params.resource_id)
    .bind::<Nullable<Timestamptz>, _>(before)
    .bind::<BigInt, _>(limit)
    .load::<ActivityRow>(&mut conn)
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let items: Vec<ActivityItem> = rows
        .into_iter()
        .map(|r| ActivityItem {
            id: r.id,
            actor_id: r.actor_id,
            actor_name: r.actor_name,
            action: r.action,
            payload: serde_json::from_str(&r.payload).unwrap_or(serde_json::Value::Null),
            ip: r.ip,
            created_at: r.created_at.to_rfc3339(),
        })
        .collect();

    Ok(Json(serde_json::json!(items)))
}

/// Strict explicit-owner check for Slides analytics reads. Deliberately does
/// not grant the admin/super-admin bypass: an unrelated admin must not read a
/// deck's counts before an explicit owner grant exists.
fn slides_owner_only(
    conn: &mut PgConnection,
    user: &AuthenticatedUser,
    deck_id: &str,
) -> bool {
    let uid = collab_user_id(user);
    let uname = collab_user_name(user);
    #[derive(QueryableByName)]
    struct OwnerRow {
        #[diesel(sql_type = Text)]
        owner: String,
    }
    let row = diesel::sql_query(
        "SELECT grantee_id AS owner FROM resource_permissions \
         WHERE resource_type = 'slides' AND resource_id = $1 \
           AND lower(btrim(grantee_type)) = 'user' \
           AND lower(btrim(role)) = 'owner' \
           AND (lower(btrim(grantee_id)) = lower(btrim($2)) \
                OR lower(btrim(grantee_id)) = lower(btrim($3)) \
                OR lower(btrim(grantee_id)) IN ( \
                    SELECT lower(btrim(u.email)) FROM users u \
                    WHERE u.id::text = $4 AND COALESCE(u.is_active, true) = true \
                    UNION \
                    SELECT lower(btrim(uea.email)) FROM user_email_accounts uea \
                    WHERE uea.user_id::text = $4 AND COALESCE(uea.is_active, true) = true \
                )) \
         LIMIT 1",
    )
    .bind::<Text, _>(deck_id)
    .bind::<Text, _>(&uid)
    .bind::<Text, _>(&uname)
    .bind::<Text, _>(user.user_id.to_string())
    .get_result::<OwnerRow>(conn)
    .optional()
    .ok()
    .flatten();
    row.is_some()
}

/// `POST /api/activity` — record an audit event from a frontend mutation
/// (edit/share/restore/transfer). The actor is always resolved server-side;
/// `action` is restricted to a small allow-list.
pub async fn record_activity_event(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    Json(req): Json<RecordActivityBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    const ALLOWED: &[&str] = &[
        "create", "edit", "comment", "delete", "resolve", "reopen", "reaction", "share", "restore",
        "transfer",
    ];
    if !ALLOWED.contains(&req.action.as_str()) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-action",
        ));
    }

    let actor_id = collab_user_id(&user);
    let actor_name = collab_user_name(&user);
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;
    // #2768 — a client-supplied event must not be attributable to a foreign
    // resource; the actor is verified but the resource must be gated too.
    if !has_collab_access(&mut conn, &user, &req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }

    // #2452 criterion 4 — the server-supplied peer address is the only IP
    // trusted here; the request body never carries one.
    let client_ip = addr.ip().to_string();
    record_activity_with_ip(
        &mut conn,
        &actor_id,
        &actor_name,
        &req.resource_type,
        &req.resource_id,
        &req.action,
        &req.payload,
        Some(client_ip.as_str()),
    );

    Ok(Json(serde_json::json!({ "success": true })))
}
