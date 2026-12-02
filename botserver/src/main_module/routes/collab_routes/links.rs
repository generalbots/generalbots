use super::*;

/// Storage owner captured on a link, for resource types whose objects live
/// under `users/{owner}/…` (#2135, #2253).
///
/// A link is redeemed by a reader with no session, so the owner cannot be
/// derived at read time: it is recorded when the link is minted. Resource
/// types that address their storage by id alone (sheets, drive files) get
/// `None` and are unaffected.
fn link_owner_id(user: &AuthenticatedUser, resource_type: &str) -> Option<String> {
    if !matches!(resource_type, "docs" | "slides" | "paper") {
        return None;
    }
    crate::security::office_owner::verified_owner_id(user)
}

/// Live share links one resource may hold at a time (#3059).
const MAX_LINKS_PER_RESOURCE: i64 = 10;

/// `POST /api/collab/links` — create a shareable link granting a role to
/// anyone with the link, optionally expiring.
pub async fn create_link(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Json(req): Json<LinkBody>,
) -> Result<Json<LinkItem>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    if !sanitize_resource(&req.resource_type, &req.resource_id) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-resource",
        ));
    }
    if !valid_editable_role(&req.role) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-collab-invalid-role",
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

    // #3059 — a resource keeps a bounded number of live links; without a cap
    // one owner could mint an unlimited set of unredeemable bearer tokens.
    #[derive(QueryableByName)]
    struct LinkCount {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let live_links =
        diesel::sql_query("SELECT COUNT(*)::bigint AS count FROM resource_links WHERE resource_type = $1 AND resource_id = $2 AND (expires_at IS NULL OR expires_at > NOW())")
            .bind::<Text, _>(&req.resource_type)
            .bind::<Text, _>(&req.resource_id)
            .get_result::<LinkCount>(&mut conn)
            .map(|row| row.count)
            .unwrap_or(0);
    if live_links >= MAX_LINKS_PER_RESOURCE {
        return Err(err(locale, StatusCode::CONFLICT, "error-collab-link-limit"));
    }

    let token = format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    );
    // #2452 — an explicit RFC3339 deadline wins over the legacy hours field.
    // Refuse a malformed or past deadline with the same localized validation
    // error the Docs dialog uses, so no link can be minted already expired.
    let expires_at = match req.expires_at.as_deref() {
        Some(raw) => {
            let parsed = chrono::DateTime::parse_from_rfc3339(raw).map_err(|_| {
                err(
                    locale,
                    StatusCode::BAD_REQUEST,
                    "error-validation-date-future",
                )
            })?;
            let deadline = parsed.with_timezone(&chrono::Utc);
            if deadline <= chrono::Utc::now() {
                return Err(err(
                    locale,
                    StatusCode::BAD_REQUEST,
                    "error-validation-date-future",
                ));
            }
            Some(deadline)
        }
        None => req
            .expires_in_hours
            .filter(|h| *h > 0)
            .map(|h| chrono::Utc::now() + chrono::Duration::hours(h)),
    };
    let created_at = chrono::Utc::now();
    // #2253 — `owner_id` is what makes a docs link redeemable without a
    // session; see `link_owner_id`.
    let owner_id = link_owner_id(&user, &req.resource_type);

    // #2452 — persist the download policy on mint. `downloads_allowed()`
    // resolves an absent flag to TRUE, so every link written here carries an
    // explicit boolean and only an explicit FALSE suppresses source bytes.
    let allow_download = req.downloads_allowed();
    diesel::sql_query(
        "INSERT INTO resource_links \
         (token, resource_type, resource_id, role, expires_at, created_by, owner_id, \
          allow_download) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind::<Text, _>(&token)
    .bind::<Text, _>(&req.resource_type)
    .bind::<Text, _>(&req.resource_id)
    .bind::<Text, _>(&req.role)
    .bind::<Nullable<Timestamptz>, _>(expires_at)
    .bind::<Text, _>(&collab_user_id(&user))
    .bind::<Nullable<Text>, _>(owner_id)
    .bind::<Bool, _>(allow_download)
    .execute(&mut conn)
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    record_activity(
        &mut conn,
        &collab_user_id(&user),
        &collab_user_name(&user),
        &req.resource_type,
        &req.resource_id,
        "share",
        &serde_json::json!({ "link_role": req.role }),
    );

    Ok(Json(LinkItem {
        token,
        role: req.role,
        expires_at: expires_at.map(|d| d.to_rfc3339()),
        created_at: created_at.to_rfc3339(),
        allow_download: Some(allow_download),
    }))
}

/// `GET /api/collab/links?resource_type=&resource_id=` — list active links.
pub async fn list_links(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(params): Query<PermissionsQuery>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<Vec<LinkItem>>, (StatusCode, Json<serde_json::Value>)> {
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
        "SELECT token, role, expires_at, created_at, allow_download FROM resource_links \
         WHERE resource_type = $1 AND resource_id = $2 \
           AND (expires_at IS NULL OR expires_at > NOW()) \
         ORDER BY created_at DESC",
    )
    .bind::<Text, _>(&params.resource_type)
    .bind::<Text, _>(&params.resource_id)
    .load::<LinkRow>(&mut conn)
    .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(
        rows.into_iter()
            .map(|r| LinkItem {
                token: r.token,
                role: r.role,
                expires_at: r.expires_at.map(|d| d.to_rfc3339()),
                created_at: r.created_at.to_rfc3339(),
                allow_download: r.allow_download,
            })
            .collect(),
    ))
}

/// `DELETE /api/collab/links/:token` — revoke a link (owner of its resource
/// only).
pub async fn revoke_link(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(token): Path<String>,
    request_locale: botcore::i18n::RequestLocale,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let locale = request_locale.locale();
    let mut conn = state
        .conn
        .get()
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    #[derive(QueryableByName)]
    struct LinkResource {
        #[diesel(sql_type = Text)]
        pub(crate) resource_type: String,
        #[diesel(sql_type = Text)]
        pub(crate) resource_id: String,
    }
    let target =
        diesel::sql_query("SELECT resource_type, resource_id FROM resource_links WHERE token = $1")
            .bind::<Text, _>(&token)
            .load::<LinkResource>(&mut conn)
            .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?
            .into_iter()
            .next()
            .ok_or_else(|| err(locale, StatusCode::NOT_FOUND, "error-collab-link-not-found"))?;

    if !owner_or_admin(&mut conn, &user, &target.resource_type, &target.resource_id) {
        return Err(err(
            locale,
            StatusCode::FORBIDDEN,
            "error-collab-owner-only",
        ));
    }
    diesel::sql_query("DELETE FROM resource_links WHERE token = $1")
        .bind::<Text, _>(&token)
        .execute(&mut conn)
        .map_err(|e| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, e))?;

    Ok(Json(serde_json::json!({ "success": true })))
}
