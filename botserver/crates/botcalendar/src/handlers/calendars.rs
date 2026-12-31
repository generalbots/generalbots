use super::*;
use botschema::calendars;

pub async fn create_calendar(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Json(input): Json<CreateCalendarRequest>,
) -> Result<Json<CalendarRecord>, StatusCode> {
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id) = (scope.org_id, scope.bot_id);
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let owner_id = crate::access::resolve_caller_user_id(&state, &caller).await;
    let now = Utc::now();

    let new_calendar = CalendarRecord {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        branch_id: scope.branch_id,
        owner_id,
        name: input.name,
        description: input.description,
        color: input.color.or(Some("#3b82f6".to_string())),
        timezone: input.timezone.or(Some("UTC".to_string())),
        is_primary: input.is_primary,
        is_visible: true,
        is_shared: false,
        created_at: now,
        updated_at: now,
    };

    let calendar = new_calendar.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        diesel::insert_into(calendars::table)
            .values(&new_calendar)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok::<_, StatusCode>(())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result?;
    info!("Created calendar: {} ({})", calendar.name, calendar.id);
    Ok(Json(calendar))
}

pub async fn list_calendars_db(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<Vec<serde_json::Value>>, StatusCode> {
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id, branch_id) = (scope.org_id, scope.bot_id, scope.branch_id);
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let owner_id = crate::access::resolve_caller_user_id(&state, &caller).await;
    let permission_headers = headers.clone();

    let result = tokio::task::spawn_blocking(move || -> Result<Vec<serde_json::Value>, StatusCode> {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let mut calendars = calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .filter(calendars::branch_id.eq(branch_id))
            .order(calendars::created_at.desc())
            .load::<CalendarRecord>(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        // #1250 — auto-provision a default calendar when the workspace
        // has none: `create_event` requires a `calendar_id`, and a fresh
        // user who opens Calendar would otherwise see an empty state with
        // no way to create events until they manually create a calendar.
        if calendars.is_empty() {
            let now = Utc::now();
            let default_calendar = CalendarRecord {
                id: Uuid::new_v4(),
                org_id,
                bot_id,
                branch_id,
                owner_id,
                name: "Default".to_string(),
                description: Some("Your default calendar".to_string()),
                color: Some("#3b82f6".to_string()),
                timezone: Some("UTC".to_string()),
                is_primary: true,
                is_visible: true,
                is_shared: false,
                created_at: now,
                updated_at: now,
            };
            // Race-safe: two concurrent first lists may both try to
            // insert; a duplicate-key error is harmless (the other won).
            if let Err(e) = diesel::insert_into(calendars::table)
                .values(&default_calendar)
                .execute(&mut conn)
            {
                log::warn!("Failed to auto-provision default calendar (likely a benign concurrent insert): {e}");
            }
            calendars = vec![default_calendar];
        }
        Ok(calendars
            .into_iter()
            .map(|calendar| {
                let permission = crate::sharing::effective_permission_for_caller(
                    &mut conn,
                    calendar.id,
                    &permission_headers,
                )
                .unwrap_or("read");
                let mut value = serde_json::to_value(&calendar)
                    .unwrap_or_else(|_| serde_json::json!({}));
                if let Some(object) = value.as_object_mut() {
                    object.insert("permission".to_string(), serde_json::json!(permission));
                    object.insert(
                        "read_only".to_string(),
                        serde_json::json!(permission == "read"),
                    );
                    object.insert("shared".to_string(), serde_json::json!(calendar.is_shared));
                }
                value
            })
            .collect())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(result?))
}

pub async fn get_calendar(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
) -> Result<Json<CalendarRecord>, StatusCode> {
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id, branch_id) = (scope.org_id, scope.bot_id, scope.branch_id);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .filter(calendars::branch_id.eq(branch_id))
            .find(id)
            .first::<CalendarRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result?.ok_or(StatusCode::NOT_FOUND).map(Json)
}

pub async fn update_calendar(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
    Json(input): Json<UpdateCalendarRequest>,
) -> Result<Json<CalendarRecord>, StatusCode> {
    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers).require_workspace()?;
    let (org_id, bot_id, branch_id) = (scope.org_id, scope.bot_id, scope.branch_id);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;

        let mut calendar = calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .filter(calendars::branch_id.eq(branch_id))
            .find(id)
            .first::<CalendarRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
            .ok_or(StatusCode::NOT_FOUND)?;

        if let Some(name) = input.name {
            calendar.name = name;
        }
        if let Some(description) = input.description {
            calendar.description = Some(description);
        }
        if let Some(color) = input.color {
            calendar.color = Some(color);
        }
        if let Some(timezone) = input.timezone {
            calendar.timezone = Some(timezone);
        }
        if let Some(is_visible) = input.is_visible {
            calendar.is_visible = is_visible;
        }
        calendar.updated_at = Utc::now();

        diesel::update(
            calendars::table
                .filter(calendars::org_id.eq(org_id))
                .filter(calendars::bot_id.eq(bot_id))
            .filter(calendars::branch_id.eq(branch_id))
                .find(id),
        )
        .set(&calendar)
        .execute(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok::<_, StatusCode>(calendar)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(result?))
}

pub async fn delete_calendar(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
) -> StatusCode {
    let pool = state.clone();
    let Ok(scope) = write_scope_from_headers(&state, &headers).require_workspace() else {
        return StatusCode::FORBIDDEN;
    };
    let (org_id, bot_id, branch_id) = (scope.org_id, scope.bot_id, scope.branch_id);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let deleted = diesel::delete(
            calendars::table
                .filter(calendars::org_id.eq(org_id))
                .filter(calendars::bot_id.eq(bot_id))
            .filter(calendars::branch_id.eq(branch_id))
                .find(id),
        )
        .execute(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        if deleted > 0 {
            Ok::<_, StatusCode>(StatusCode::NO_CONTENT)
        } else {
            Ok(StatusCode::NOT_FOUND)
        }
    })
    .await;

    match result {
        Ok(Ok(status)) => status,
        _ => StatusCode::INTERNAL_SERVER_ERROR,
    }
}
