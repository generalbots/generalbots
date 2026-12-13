use super::*;
use botschema::calendar_events;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictCheckRequest {
    pub calendar_id: Uuid,
    /// #3510 — extra calendars to treat as busy (shared calendars loaded by the
    /// app). Empty keeps the single-calendar behaviour every existing caller
    /// relies on; ids outside the caller's scope match nothing.
    #[serde(default)]
    pub calendar_ids: Vec<Uuid>,
    pub start_time: DateTime<Utc>,
    pub end_time: DateTime<Utc>,
    pub exclude_event_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictCheckResponse {
    pub has_conflicts: bool,
    pub conflicts: Vec<CalendarEvent>,
}

pub async fn check_conflicts_api(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
    Json(req): Json<ConflictCheckRequest>,
) -> Result<Json<ConflictCheckResponse>, StatusCode> {
    let pool = state.clone();
    let (org_id, bot_id) = match state.get() {
        Ok(mut conn) => resolve_scope(&headers, &mut conn),
        Err(_) => (Uuid::nil(), Uuid::nil()),
    };

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        // The event's own calendar always participates; the caller may add the
        // shared calendars it displays so a move is previewed across all of them.
        let mut calendar_ids = req.calendar_ids;
        if !calendar_ids.contains(&req.calendar_id) {
            calendar_ids.insert(0, req.calendar_id);
        }
        calendar_ids.truncate(50);
        let records = detect_conflicts(
            &mut conn,
            org_id,
            bot_id,
            &calendar_ids,
            req.start_time,
            req.end_time,
            req.exclude_event_id,
        )
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let events: Vec<CalendarEvent> = records.into_iter().map(record_to_event).collect();
        Ok::<_, StatusCode>(events)
    })
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let conflicts = result?;
    Ok(Json(ConflictCheckResponse {
        has_conflicts: !conflicts.is_empty(),
        conflicts,
    }))
}

pub(crate) fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub(crate) fn detect_conflicts(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    calendar_ids: &[Uuid],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    exclude_event_id: Option<Uuid>,
) -> Result<Vec<CalendarEventRecord>, diesel::result::Error> {
    use diesel::ExpressionMethods;
    let mut q = calendar_events::table
        .filter(calendar_events::org_id.eq(org_id))
        .filter(calendar_events::bot_id.eq(bot_id))
        .filter(calendar_events::calendar_id.eq_any(calendar_ids))
        .filter(calendar_events::start_time.lt(end))
        .filter(calendar_events::end_time.gt(start))
        .into_boxed();
    if let Some(eid) = exclude_event_id {
        q = q.filter(calendar_events::id.ne(eid));
    }
    q.order(calendar_events::start_time.asc())
        .load::<CalendarEventRecord>(conn)
}
