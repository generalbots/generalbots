use super::*;
use botschema::{calendar_events, calendars};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConflictCheckRequest {
    /// Optional: a null/absent value checks every calendar in the caller's
    /// workspace, matching how the create form works before a calendar is
    /// chosen.
    #[serde(default)]
    pub calendar_id: Option<Uuid>,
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
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let scope = super::scope::resolve_calendar_scope(&headers, &mut conn);
        let (org_id, bot_id) = (scope.org_id, scope.bot_id);
        if org_id.is_nil() || bot_id.is_nil() || scope.branch_id.is_nil() {
            return Err(StatusCode::FORBIDDEN);
        }
        // The event's own calendar always participates; the caller may add the
        // shared calendars it displays so a move is previewed across all of them.
        let mut calendar_ids = merge_calendar_ids(req.calendar_id, req.calendar_ids);
        if calendar_ids.is_empty() {
            calendar_ids = calendars::table
                .filter(calendars::org_id.eq(org_id))
                .filter(calendars::bot_id.eq(bot_id))
                .filter(calendars::branch_id.eq(scope.branch_id))
                .order(calendars::created_at.asc())
                .limit(50)
                .select(calendars::id)
                .load::<Uuid>(&mut conn)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        }
        if calendar_ids.is_empty() {
            return Ok(Vec::new());
        }
        let records = detect_conflicts(
            &mut conn,
            org_id,
            bot_id,
            scope.branch_id,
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

/// Normalizes the calendar ids a conflict check operates on: the primary
/// calendar first, then any extra calendars, de-duplicated, without nil ids
/// and capped at 50 so a single request cannot scan every calendar in the
/// workspace.
pub(crate) fn merge_calendar_ids(primary: Option<Uuid>, extra: Vec<Uuid>) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = Vec::new();
    for id in primary.into_iter().chain(extra) {
        if !id.is_nil() && !ids.contains(&id) && ids.len() < 50 {
            ids.push(id);
        }
    }
    ids
}

pub(crate) fn detect_conflicts(
    conn: &mut diesel::PgConnection,
    org_id: Uuid,
    bot_id: Uuid,
    branch_id: Uuid,
    calendar_ids: &[Uuid],
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    exclude_event_id: Option<Uuid>,
) -> Result<Vec<CalendarEventRecord>, diesel::result::Error> {
    use diesel::ExpressionMethods;
    let mut q = calendar_events::table
        .filter(calendar_events::org_id.eq(org_id))
        .filter(calendar_events::bot_id.eq(bot_id))
        .filter(calendar_events::branch_id.eq(branch_id))
        .filter(calendar_events::calendar_id.eq_any(calendar_ids))
        .filter(calendar_events::start_time.lt(end))
        .filter(calendar_events::end_time.gt(start))
        // Cancelled and transparent events are visible on the grid but do
        // not occupy the slot the caller is about to book.
        .filter(calendar_events::status.ne("cancelled"))
        .filter(calendar_events::busy_status.ne("free"))
        .into_boxed();
    if let Some(eid) = exclude_event_id {
        q = q.filter(calendar_events::id.ne(eid));
    }
    q.order(calendar_events::start_time.asc())
        .load::<CalendarEventRecord>(conn)
}

#[cfg(test)]
mod conflict_id_tests {
    use super::*;

    #[test]
    fn conflict_ids_put_the_primary_first_and_skip_duplicates_and_nil() {
        let primary = Uuid::new_v4();
        let extra = Uuid::new_v4();
        let ids = merge_calendar_ids(Some(primary), vec![extra, primary, Uuid::nil()]);
        assert_eq!(ids, vec![primary, extra]);
        assert!(merge_calendar_ids(None, vec![Uuid::nil()]).is_empty());
    }

    #[test]
    fn conflict_ids_are_capped() {
        let extra: Vec<Uuid> = (0..60).map(|_| Uuid::new_v4()).collect();
        assert_eq!(merge_calendar_ids(None, extra).len(), 50);
    }
}
