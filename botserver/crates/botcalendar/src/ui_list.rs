use super::*;
use crate::conflicts::html_escape;
use crate::ui_events::safe_calendar_color;
use botschema::{calendar_events, calendars};

/// One entry of the calendar list fragment. Same stored, user-controlled
/// fields as the sidebar in `ui_events`: the name is escaped and the color is
/// restricted to a hex literal so neither can inject markup (#3625).
fn render_calendar_list_item(id: Uuid, name: &str, color: Option<&str>, visible: bool) -> String {
    let checked = if visible { "checked" } else { "" };
    format!(
        r#"<div class="calendar-item" data-calendar-id="{}">
<span class="calendar-checkbox {}" style="background: {};" onclick="toggleCalendar(this)"></span>
<span class="calendar-name">{}</span>
</div>"#,
        id,
        checked,
        safe_calendar_color(color),
        html_escape(name)
    )
}

pub async fn list_calendars_api(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
) -> Json<serde_json::Value> {
    let pool = state.clone();
    let (org_id, bot_id) = match state.get() {
        Ok(mut conn) => resolve_scope(&headers, &mut conn),
        Err(_) => (Uuid::nil(), Uuid::nil()),
    };
    let permission_headers = headers.clone();

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        let calendars = calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .load::<CalendarRecord>(&mut conn)
            .ok()?;
        Some(
            calendars
                .into_iter()
                .map(|calendar| {
                    let permission = crate::sharing::effective_permission_for_caller(
                        &mut conn,
                        calendar.id,
                        &permission_headers,
                    )
                    .unwrap_or("read");
                    (calendar, permission)
                })
                .collect::<Vec<_>>(),
        )
    })
    .await;

    match result {
        Ok(Some(cals)) => {
            let calendar_list: Vec<serde_json::Value> = cals
                .iter()
                .map(|(c, permission)| {
                    serde_json::json!({
                        "id": c.id,
                        "name": c.name,
                        "color": c.color,
                        // #3680 — review inspector resolves the calendar's
                        // recorded timezone without an extra request.
                        "timezone": c.timezone,
                        "visible": c.is_visible,
                        // #3510 — the free-slot dialog labels shared calendars.
                        "shared": c.is_shared,
                        // #3680 — share permission is exposed so the UI can
                        // disable writes with a localized reason.
                        "permission": permission,
                        "read_only": *permission == "read"
                    })
                })
                .collect();
            Json(serde_json::json!({ "calendars": calendar_list }))
        }
        _ => Json(serde_json::json!({
            "calendars": [{
                "id": "default",
                "name": "My Calendar",
                "color": "#3b82f6",
                "timezone": "UTC",
                "visible": true,
                "permission": "owner",
                "read_only": false
            }]
        })),
    }
}

pub async fn list_calendars_html(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
) -> Html<String> {
    let pool = state.clone();
    let (org_id, bot_id) = match state.get() {
        Ok(mut conn) => resolve_scope(&headers, &mut conn),
        Err(_) => (Uuid::nil(), Uuid::nil()),
    };

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .load::<CalendarRecord>(&mut conn)
            .ok()
    })
    .await;

    match result {
        Ok(Some(cals)) if !cals.is_empty() => {
            let html: String = cals
                .iter()
                .map(|c| {
                    render_calendar_list_item(c.id, &c.name, c.color.as_deref(), c.is_visible)
                })
                .collect();
            Html(html)
        }
        _ => Html(
            r#"
<div class="calendar-item" data-calendar-id="default">
<span class="calendar-checkbox checked" style="background: #3b82f6;" onclick="toggleCalendar(this)"></span>
<span class="calendar-name">My Calendar</span>
</div>
"#
            .to_string(),
        ),
    }
}

pub async fn upcoming_events_api(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
) -> Json<serde_json::Value> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = match state.get() {
        Ok(mut conn) => resolve_scope(&headers, &mut conn),
        Err(_) => (Uuid::nil(), Uuid::nil()),
    };
    let now = Utc::now();
    let end = now + chrono::Duration::days(7);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .filter(calendar_events::start_time.ge(now))
            .filter(calendar_events::start_time.le(end))
            .order(calendar_events::start_time.asc())
            .limit(10)
            .load::<CalendarEventRecord>(&mut conn)
            .ok()
    })
    .await;

    match result {
        Ok(Some(events)) => {
            let event_list: Vec<serde_json::Value> = events
                .iter()
                .filter(|e| crate::access::event_visible_to(e, &caller))
                .map(|e| {
                    serde_json::json!({
                        "id": e.id,
                        "title": e.title,
                        "start_time": e.start_time,
                        "end_time": e.end_time,
                        "location": e.location
                    })
                })
                .collect();
            Json(serde_json::json!({ "events": event_list }))
        }
        _ => Json(serde_json::json!({
            "events": [],
            "message": "No upcoming events"
        })),
    }
}

pub async fn upcoming_events_html(
    State(state): State<Arc<DbPool>>,
    headers: axum::http::HeaderMap,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = match state.get() {
        Ok(mut conn) => resolve_scope(&headers, &mut conn),
        Err(_) => (Uuid::nil(), Uuid::nil()),
    };
    let now = Utc::now();
    let end = now + chrono::Duration::days(7);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;
        calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .filter(calendar_events::start_time.ge(now))
            .filter(calendar_events::start_time.le(end))
            .order(calendar_events::start_time.asc())
            .limit(5)
            .load::<CalendarEventRecord>(&mut conn)
            .ok()
    })
    .await;

    match result {
        Ok(Some(events)) if !events.is_empty() => {
            let html: String = events
                .iter()
                .filter(|e| crate::access::event_visible_to(e, &caller))
                .map(|e| {
                    let color = e.color.as_deref().unwrap_or("#3b82f6");
                    let time = e.start_time.format("%b %d, %H:%M").to_string();
                    format!(
                        r#"<div class="upcoming-event">
<div class="upcoming-color" style="background: {};"></div>
<div class="upcoming-info">
<span class="upcoming-title">{}</span>
<span class="upcoming-time">{}</span>
</div>
</div>"#,
                        html_escape(&color),
                        html_escape(&e.title),
                        html_escape(&time)
                    )
                })
                .collect();
            Html(html)
        }
        _ => Html(
            r#"
<div class="upcoming-event">
<div class="upcoming-color" style="background: #3b82f6;"></div>
<div class="upcoming-info">
<span class="upcoming-title">No upcoming events</span>
<span class="upcoming-time">Create your first event</span>
</div>
</div>
"#
            .to_string(),
        ),
    }
}

pub async fn new_event_form() -> Html<String> {
    Html(
        r#"
<div class="event-form-content">
<p>Create a new event using the form on the right panel.</p>
</div>
"#
        .to_string(),
    )
}

pub async fn new_calendar_form() -> Html<String> {
    Html(
        r##"<form class="calendar-form" hx-post="/api/calendar/calendars" hx-swap="none">
<div class="form-group">
<label>Calendar Name</label>
<input type="text" name="name" placeholder="My Calendar" required />
</div>
<div class="form-group">
<label>Color</label>
<div class="color-options">
<label><input type="radio" name="color" value="#3b82f6" checked /><span class="color-dot" style="background:#3b82f6"></span></label>
<label><input type="radio" name="color" value="#22c55e" /><span class="color-dot" style="background:#22c55e"></span></label>
<label><input type="radio" name="color" value="#f59e0b" /><span class="color-dot" style="background:#f59e0b"></span></label>
<label><input type="radio" name="color" value="#ef4444" /><span class="color-dot" style="background:#ef4444"></span></label>
<label><input type="radio" name="color" value="#8b5cf6" /><span class="color-dot" style="background:#8b5cf6"></span></label>
</div>
</div>
<div class="form-actions">
<button type="button" class="btn-secondary" onclick="this.closest('.modal').classList.add('hidden')">Cancel</button>
<button type="submit" class="btn-primary">Create Calendar</button>
</div>
</form>"##
            .to_string(),
    )
}

pub fn configure_calendar_routes() -> Router<Arc<DbPool>> {
    Router::new()
        .route(
            "/api/calendar/calendars",
            get(list_calendars_db).post(create_calendar),
        )
        .route(
            "/api/calendar/calendars/:id",
            get(get_calendar)
                .put(update_calendar)
                .delete(delete_calendar),
        )
        .route("/api/calendar/resources", get(list_resources_api))
        .route("/api/calendar/calendars/:id/share", post(share_calendar))
        .route("/api/calendar/calendars/:id/export", get(export_ical))
        .route("/api/calendar/calendars/:id/import", post(import_ical))
        .route(API_CALENDAR_EVENTS, get(list_events).post(create_event))
        .route(
            API_CALENDAR_EVENT_BY_ID,
            get(get_event).put(update_event).delete(delete_event),
        )
        .route(API_CALENDAR_UPCOMING_JSON, get(upcoming_events_api))
        .route("/api/calendar/events/:id/rsvp", post(rsvp_event))
        .route("/api/calendar/events/:id/notify", post(notify_event))
        .route("/api/calendar/events/:id/attendees", get(list_attendees))
        .route("/api/calendar/conflicts", post(check_conflicts_api))
        // #3510 — window free/busy search across the caller's calendars.
        .route("/api/calendar/free-slots", post(find_free_slots_api))
}

#[cfg(test)]
mod escaping_tests {
    use super::*;

    #[test]
    fn list_calendar_name_and_color_are_neutralized() {
        let html = render_calendar_list_item(
            Uuid::nil(),
            "<img src=x onerror=alert(1)>",
            Some("\"><script>alert(2)</script>"),
            true,
        );
        assert!(
            !html.contains("<img"),
            "raw name reached the fragment: {html}"
        );
        assert!(
            !html.contains("<script"),
            "raw color reached the fragment: {html}"
        );
        assert!(
            html.contains("&lt;img src=x onerror=alert(1)&gt;"),
            "escaped name missing: {html}"
        );
        assert!(
            html.contains("background: #3b82f6;"),
            "unsafe color was not replaced by the default: {html}"
        );
    }
}
