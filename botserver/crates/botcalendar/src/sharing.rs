use super::*;
use botschema::{calendar_events, calendar_shares, calendars};
use botsecurity_core::upload_policy::{self, UploadClass};

/// #3680 — canonical share permission values. Unknown/legacy spellings are
/// normalized conservatively; a read-only share can never become writable.
pub(crate) fn normalize_share_permission(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "read" | "read_only" | "read-only" | "readonly" | "view" | "viewer" => Some("read"),
        "write" | "edit" | "editor" | "edit_all" | "editor_all" => Some("write"),
        "owner" => Some("owner"),
        _ => None,
    }
}

pub(crate) fn permission_for_caller(
    conn: &mut PgConnection,
    calendar_id: Uuid,
    headers: &axum::http::HeaderMap,
) -> Result<Option<String>, diesel::result::Error> {
    let shares = calendar_shares::table
        .filter(calendar_shares::calendar_id.eq(calendar_id))
        .load::<CalendarShareRecord>(conn)?;
    let caller_user = botsecurity_core::tenant::user_id_from_request(headers)
        .and_then(|value| Uuid::parse_str(&value).ok());
    let caller_email = botsecurity_core::tenant::email_from_request(headers)
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty());
    for share in shares {
        let user_match = match (share.shared_with_user_id, caller_user) {
            (Some(shared), Some(caller)) => shared == caller,
            _ => false,
        };
        let email_match = match (share.shared_with_email.as_deref(), caller_email.as_deref()) {
            (Some(shared), Some(caller)) => shared.trim().eq_ignore_ascii_case(caller),
            _ => false,
        };
        if user_match || email_match {
            return Ok(Some(
                normalize_share_permission(&share.permission)
                    .unwrap_or("read")
                    .to_string(),
            ));
        }
    }
    Ok(None)
}

/// Effective permission exposed to the UI: `owner`, `write` or `read`.
pub(crate) fn effective_permission_for_caller(
    conn: &mut PgConnection,
    calendar_id: Uuid,
    headers: &axum::http::HeaderMap,
) -> Result<&'static str, diesel::result::Error> {
    let permission = permission_for_caller(conn, calendar_id, headers)?;
    Ok(match permission.as_deref() {
        Some("read") => "read",
        Some("write") => "write",
        _ => "owner",
    })
}

#[derive(Debug)]
pub struct CalendarWriteError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl CalendarWriteError {
    pub fn read_only() -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "calendar_read_only",
            message: "This calendar is shared read-only and cannot be changed.".to_string(),
        }
    }
}

impl From<StatusCode> for CalendarWriteError {
    fn from(status: StatusCode) -> Self {
        let code = match status {
            StatusCode::NOT_FOUND => "calendar_not_found",
            StatusCode::FORBIDDEN => "calendar_forbidden",
            StatusCode::CONFLICT => "calendar_conflict",
            StatusCode::BAD_REQUEST => "calendar_bad_request",
            StatusCode::UNAUTHORIZED => "calendar_unauthorized",
            _ => "calendar_error",
        };
        Self {
            status,
            code,
            message: status
                .canonical_reason()
                .unwrap_or("Calendar request failed")
                .to_string(),
        }
    }
}

impl axum::response::IntoResponse for CalendarWriteError {
    fn into_response(self) -> axum::response::Response {
        (
            self.status,
            Json(serde_json::json!({
                "error": self.code,
                "code": self.code,
                "message": self.message
            })),
        )
            .into_response()
    }
}

pub(crate) async fn ensure_calendar_writable(
    state: &Arc<DbPool>,
    headers: &axum::http::HeaderMap,
    calendar_id: Uuid,
) -> Result<(), CalendarWriteError> {
    let pool = state.clone();
    let headers = headers.clone();
    let permission = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        permission_for_caller(&mut conn, calendar_id, &headers)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await
    .map_err(|_| CalendarWriteError::from(StatusCode::INTERNAL_SERVER_ERROR))?
    .map_err(CalendarWriteError::from)?;
    if permission.as_deref() == Some("read") {
        return Err(CalendarWriteError::read_only());
    }
    Ok(())
}

pub async fn share_calendar(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
    Json(input): Json<ShareCalendarRequest>,
) -> Result<Json<CalendarShareRecord>, StatusCode> {
    let pool = state.clone();
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let permission = normalize_share_permission(&input.permission)
        .ok_or(StatusCode::BAD_REQUEST)?;
    if permission == "owner" {
        return Err(StatusCode::BAD_REQUEST);
    }

    // The calendar being shared must belong to the caller's scope.
    let owned = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .find(id)
            .first::<CalendarRecord>(&mut conn)
            .optional()
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if owned?.is_none() {
        return Err(StatusCode::NOT_FOUND);
    }
    let pool = state.clone();
    let new_share = CalendarShareRecord {
        id: Uuid::new_v4(),
        calendar_id: id,
        shared_with_user_id: input.user_id,
        shared_with_email: input.email,
        permission: permission.to_string(),
        created_at: Utc::now(),
    };

    let share = new_share.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        diesel::insert_into(calendar_shares::table)
            .values(&new_share)
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        diesel::update(calendars::table.find(id))
            .set(calendars::is_shared.eq(true))
            .execute(&mut conn)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        Ok::<_, StatusCode>(())
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    result?;
    Ok(Json(share))
}

pub async fn export_ical(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(calendar_id): Path<Uuid>,
) -> impl IntoResponse {
    let pool = state.clone();
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        let calendar = calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .find(calendar_id)
            .first::<CalendarRecord>(&mut conn)
            .optional()
            .ok()??;

        let events = calendar_events::table
            .filter(calendar_events::calendar_id.eq(calendar_id))
            .load::<CalendarEventRecord>(&mut conn)
            .ok()?;

        let event_list: Vec<CalendarEvent> = events.into_iter().map(record_to_event).collect();
        Some(export_to_ical(&event_list, &calendar.name))
    })
    .await;

    match result {
        Ok(Some(ical)) => (
            StatusCode::OK,
            [(
                axum::http::header::CONTENT_TYPE,
                "text/calendar; charset=utf-8",
            )],
            ical,
        )
            .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn import_ical(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Path(calendar_id): Path<Uuid>,
    body: String,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    // #2132 — an iCal document is an upload: the payload must be the calendar
    // text it claims to be, not markup or an executable disguised as `.ics`.
    if let Err(error) = upload_policy::validate_upload(
        UploadClass::CalendarImport,
        "import.ics",
        "text/calendar",
        body.as_bytes(),
    ) {
        return Err(upload_policy::rejection_message(&error, &headers));
    }

    let pool = state.clone();
    let scope = write_scope_from_headers(&state, &headers);
    let (org_id, bot_id, branch_id) = (scope.org_id, scope.bot_id, scope.branch_id);
    let owner_id = Uuid::nil();

    // #2894 — the iCal is imported into the path calendar; never let a caller
    // write events into a calendar outside their verified org/bot/branch.
    if let Err(status) = ensure_calendar_in_scope(&state, &scope, calendar_id).await {
        return Err((
            status,
            "calendar not found or outside caller scope".to_string(),
        ));
    }

    let events = import_from_ical(&body, &owner_id.to_string(), calendar_id);
    let count = events.len();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let now = Utc::now();

        for event in events {
            let record = CalendarEventRecord {
                id: event.id,
                org_id,
                bot_id,
                branch_id,
                calendar_id,
                owner_id,
                title: event.title,
                description: event.description,
                location: event.location,
                start_time: event.start_time,
                end_time: event.end_time,
                all_day: event.all_day,
                recurrence_rule: event.recurrence,
                recurrence_id: None,
                color: event.color,
                status: event.status,
                visibility: "default".to_string(),
                busy_status: "busy".to_string(),
                reminders: serde_json::json!([]),
                attendees: serde_json::to_value(&event.attendees).unwrap_or(serde_json::json!([])),
                conference_data: None,
                metadata: serde_json::json!({}),
                created_at: now,
                updated_at: now,
                timezone: None,
                recurrence_original_start: None,
            };

            diesel::insert_into(calendar_events::table)
                .values(&record)
                .execute(&mut conn)
                .ok();
        }

        Ok::<_, StatusCode>(())
    })
    .await
    .map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "calendar import failed".to_string(),
        )
    })?;

    result.map_err(|status| (status, "calendar import failed".to_string()))?;
    Ok(Json(serde_json::json!({ "imported": count })))
}
