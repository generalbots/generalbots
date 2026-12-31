use super::*;
use crate::conflicts::html_escape;
use botschema::calendar_events;

/// Pure tenant-ownership predicate for the calendar HTMX fragment reads (issue
/// #2898). The unfiltered fragments used to list every tenant's calendars and
/// events. Every fragment query is now constrained by the `org_id`/`bot_id`
/// resolved from the caller's signed headers — never by a client-supplied id —
/// and this DB-free predicate applies the same rule to rows that carry their
/// scope columns in the projection, as a defense-in-depth guard before
/// rendering. Keeping it pure lets the two-tenant isolation rule be tested
/// offline, without a running server.
pub fn fragment_row_in_scope(
    row_org_id: Uuid,
    row_bot_id: Uuid,
    caller_org_id: Uuid,
    caller_bot_id: Uuid,
) -> bool {
    row_org_id == caller_org_id && row_bot_id == caller_bot_id
}

pub async fn ui_today_events_count(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        let today = Utc::now().date_naive();
        let today_start = today.and_hms_opt(0, 0, 0)?;
        let today_end = today.and_hms_opt(23, 59, 59)?;

        let rows = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .filter(calendar_events::start_time.ge(today_start))
            .filter(calendar_events::start_time.le(today_end))
            .select((
                calendar_events::visibility,
                calendar_events::owner_id,
                calendar_events::metadata,
            ))
            .load::<(String, Uuid, serde_json::Value)>(&mut conn)
            .ok()?;
        Some(
            rows.into_iter()
                .filter(|(visibility, owner_id, metadata)| {
                    crate::access::event_parts_visible_to(
                        visibility,
                        *owner_id,
                        metadata,
                        &caller,
                    )
                })
                .count() as i64,
        )
    })
    .await
    .ok()
    .flatten();

    Html(result.unwrap_or(0).to_string())
}

#[derive(Debug, Deserialize, Default)]
pub struct MonthQuery {
    pub year: Option<i32>,
    pub month: Option<u32>,
}

pub async fn ui_month_view(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Query(query): Query<MonthQuery>,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);
    let now = Utc::now();
    let year = query.year.unwrap_or(now.year());
    let month = query.month.unwrap_or(now.month());

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        let first_day = NaiveDate::from_ymd_opt(year, month, 1)?;
        let last_day = if month == 12 {
            NaiveDate::from_ymd_opt(year + 1, 1, 1)?
        } else {
            NaiveDate::from_ymd_opt(year, month + 1, 1)?
        }
        .pred_opt()?;

        let start = first_day.and_hms_opt(0, 0, 0)?;
        let end = last_day.and_hms_opt(23, 59, 59)?;

        let events = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .filter(calendar_events::start_time.ge(start))
            .filter(calendar_events::start_time.le(end))
            .select((
                calendar_events::id,
                calendar_events::title,
                calendar_events::start_time,
                calendar_events::color,
                calendar_events::visibility,
                calendar_events::owner_id,
                calendar_events::metadata,
            ))
            .load::<(
                Uuid,
                String,
                DateTime<Utc>,
                Option<String>,
                String,
                Uuid,
                serde_json::Value,
            )>(&mut conn)
            .ok()?;

        Some((first_day, last_day, events))
    })
    .await
    .ok()
    .flatten();

    match result {
        Some((first_day, last_day, events)) => {
            let events: Vec<_> = events
                .into_iter()
                .filter(|(_, _, _, _, visibility, owner_id, metadata)| {
                    crate::access::event_parts_visible_to(
                        visibility,
                        *owner_id,
                        metadata,
                        &caller,
                    )
                })
                .collect();
            let month_name = first_day.format("%B %Y").to_string();
            let start_weekday = first_day.weekday().num_days_from_sunday();

            let mut days_html = String::new();

            for _ in 0..start_weekday {
                days_html.push_str(r#"<div class="calendar-day empty"></div>"#);
            }

            let mut current = first_day;
            while current <= last_day {
                let day_num = current.day();
                let day_events: Vec<_> = events
                    .iter()
                    .filter(|(_, _, start, _, ..)| start.date_naive() == current)
                    .collect();

                let events_dots: String = day_events
                    .iter()
                    .take(3)
                    .map(|(_, _, _, color, ..)| {
                        let c = color.clone().unwrap_or_else(|| "#3b82f6".to_string());
                        format!(
                            r##"<span class="event-dot" style="background: {};"></span>"##,
                            html_escape(&c)
                        )
                    })
                    .collect();

                let is_today = current == Utc::now().date_naive();
                let today_class = if is_today { "today" } else { "" };

                days_html.push_str(&format!(
                    r##"<div class="calendar-day {}" data-date="{}"
hx-get="/api/ui/calendar/day?date={}" hx-target="#day-events">
<span class="day-number">{}</span>
<div class="day-events">{}</div>
</div>"##,
                    today_class, current, current, day_num, events_dots
                ));

                current = current.succ_opt().unwrap_or(current);
            }

            let prev_month = if month == 1 { 12 } else { month - 1 };
            let prev_year = if month == 1 { year - 1 } else { year };
            let next_month = if month == 12 { 1 } else { month + 1 };
            let next_year = if month == 12 { year + 1 } else { year };

            Html(format!(
                r##"<div class="calendar-month">
<div class="month-header">
<button class="btn-icon" hx-get="/api/ui/calendar/month?year={}&month={}" hx-target="#calendar-view">&lt;</button>
<h3>{}</h3>
<button class="btn-icon" hx-get="/api/ui/calendar/month?year={}&month={}" hx-target="#calendar-view">&gt;</button>
</div>
<div class="weekdays">
<div>Sun</div><div>Mon</div><div>Tue</div><div>Wed</div><div>Thu</div><div>Fri</div><div>Sat</div>
</div>
<div class="days-grid">{}</div>
</div>"##,
                prev_year, prev_month, month_name, next_year, next_month, days_html
            ))
        }
        None => Html(
            r##"<div class="empty-state">
<p>Could not load calendar</p>
</div>"##
                .to_string(),
        ),
    }
}

#[derive(Debug, Deserialize)]
pub struct DayQuery {
    pub date: NaiveDate,
}

pub async fn ui_day_events(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Query(query): Query<DayQuery>,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);
    let date = query.date;

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        let start = date.and_hms_opt(0, 0, 0)?;
        let end = date.and_hms_opt(23, 59, 59)?;

        calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .filter(calendar_events::start_time.ge(start))
            .filter(calendar_events::start_time.le(end))
            .order(calendar_events::start_time.asc())
            .select((
                calendar_events::id,
                calendar_events::title,
                calendar_events::start_time,
                calendar_events::end_time,
                calendar_events::color,
                calendar_events::all_day,
                calendar_events::visibility,
                calendar_events::owner_id,
                calendar_events::metadata,
            ))
            .load::<(
                Uuid,
                String,
                DateTime<Utc>,
                DateTime<Utc>,
                Option<String>,
                bool,
                String,
                Uuid,
                serde_json::Value,
            )>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    let date_str = date.format("%A, %B %d, %Y").to_string();

    match result {
        Some(events) if !events.is_empty() => {
            let items: String = events
                .iter()
                .filter(
                    |(_, _, _, _, _, _, visibility, owner_id, metadata)| {
                        crate::access::event_parts_visible_to(
                            visibility,
                            *owner_id,
                            metadata,
                            &caller,
                        )
                    },
                )
                .map(|(id, title, start, end, color, all_day, ..)| {
                    let event_color = color.clone().unwrap_or_else(|| "#3b82f6".to_string());
                    let time_str = if *all_day {
                        "All day".to_string()
                    } else {
                        format!("{} - {}", start.format("%H:%M"), end.format("%H:%M"))
                    };

                    format!(
                        r##"<div class="day-event-item" style="border-left: 4px solid {};"
hx-get="/api/ui/calendar/events/{}" hx-target="#event-detail">
<span class="event-time">{}</span>
<span class="event-title">{}</span>
</div>"##,
                        html_escape(&event_color),
                        id,
                        time_str,
                        html_escape(title)
                    )
                })
                .collect();

            Html(format!(
                r##"<div class="day-events-panel">
<h4>{}</h4>
<div class="events-list">{}</div>
</div>"##,
                date_str, items
            ))
        }
        _ => Html(format!(
            r##"<div class="day-events-panel">
<h4>{}</h4>
<div class="empty-state">
<p>No events on this day</p>
</div>
</div>"##,
            date_str
        )),
    }
}

pub async fn ui_new_event_form() -> Html<String> {
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let time = now.format("%H:00").to_string();
    let end_time = (now + Duration::hours(1)).format("%H:00").to_string();

    Html(format!(
        r##"<div class="modal-header">
<h3>New Event</h3>
<button class="btn-close" onclick="closeModal()">&times;</button>
</div>
<form class="event-form" hx-post="/api/calendar/events" hx-swap="none" hx-on::after-request="closeModal(); htmx.trigger('#calendar-view', 'refresh')">
<div class="form-group">
<label>Title</label>
<input type="text" name="title" placeholder="Event title" required />
</div>
<div class="form-row">
<div class="form-group">
<label>Date</label>
<input type="date" name="date" value="{}" required />
</div>
<div class="form-group">
<label>All Day</label>
<input type="checkbox" name="all_day" onchange="toggleTimeInputs(this)" />
</div>
</div>
<div class="form-row time-inputs">
<div class="form-group">
<label>Start Time</label>
<input type="time" name="start_time" value="{}" />
</div>
<div class="form-group">
<label>End Time</label>
<input type="time" name="end_time" value="{}" />
</div>
</div>
<div class="form-group">
<label>Location</label>
<input type="text" name="location" placeholder="Add location" />
</div>
<div class="form-group">
<label>Description</label>
<textarea name="description" rows="3" placeholder="Add description"></textarea>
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
<button type="button" class="btn btn-secondary" onclick="closeModal()">Cancel</button>
<button type="submit" class="btn btn-primary">Create Event</button>
</div>
</form>"##,
        date, time, end_time
    ))
}

pub async fn ui_new_calendar_form() -> Html<String> {
    Html(
        r##"<div class="modal-header">
<h3>New Calendar</h3>
<button class="btn-close" onclick="closeModal()">&times;</button>
</div>
<form class="calendar-form" hx-post="/api/calendar/calendars" hx-swap="none" hx-on::after-request="closeModal(); htmx.trigger('#calendars-sidebar', 'refresh')">
<div class="form-group">
<label>Calendar Name</label>
<input type="text" name="name" placeholder="My Calendar" required />
</div>
<div class="form-group">
<label>Description</label>
<textarea name="description" rows="2" placeholder="Calendar description"></textarea>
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
<div class="form-group">
<label>Timezone</label>
<select name="timezone">
<option value="UTC">UTC</option>
<option value="America/New_York">Eastern Time</option>
<option value="America/Chicago">Central Time</option>
<option value="America/Denver">Mountain Time</option>
<option value="America/Los_Angeles">Pacific Time</option>
<option value="Europe/London">London</option>
<option value="Europe/Paris">Paris</option>
<option value="Asia/Tokyo">Tokyo</option>
</select>
</div>
<div class="form-actions">
<button type="button" class="btn btn-secondary" onclick="closeModal()">Cancel</button>
<button type="submit" class="btn btn-primary">Create Calendar</button>
</div>
</form>"##
        .to_string(),
    )
}

pub fn configure_calendar_ui_routes() -> Router<Arc<DbPool>> {
    Router::new()
        .route("/api/ui/calendar/events", get(ui_events_list))
        .route("/api/ui/calendar/events/count", get(ui_events_count))
        .route("/api/ui/calendar/events/today", get(ui_today_events_count))
        .route("/api/ui/calendar/events/:id", get(ui_event_detail))
        .route("/api/ui/calendar/calendars", get(ui_calendars_sidebar))
        .route("/api/ui/calendar/upcoming", get(ui_upcoming_events))
        .route("/api/ui/calendar/month", get(ui_month_view))
        .route("/api/ui/calendar/day", get(ui_day_events))
        .route("/api/ui/calendar/new-event", get(ui_new_event_form))
        .route("/api/ui/calendar/new-calendar", get(ui_new_calendar_form))
        // The suite's "Add calendar" button uses this spelling; without the
        // alias it fell through to default-deny 404 and no dialog appeared.
        .route("/api/ui/calendar/calendars/new", get(ui_new_calendar_form))
}

#[cfg(test)]
mod fragment_scope_tests {
    use super::*;

    #[test]
    fn a_rows_own_scope_is_visible() {
        let (org, bot) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert!(fragment_row_in_scope(org, bot, org, bot));
    }

    #[test]
    fn two_tenants_cannot_see_each_others_rows() {
        let (alice_org, alice_bot) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let (bob_org, bob_bot) = (Uuid::from_u128(3), Uuid::from_u128(4));
        assert!(!fragment_row_in_scope(
            alice_org, alice_bot, bob_org, bob_bot
        ));
        assert!(!fragment_row_in_scope(
            bob_org, bob_bot, alice_org, alice_bot
        ));
        assert!(fragment_row_in_scope(
            alice_org, alice_bot, alice_org, alice_bot
        ));
    }

    #[test]
    fn a_foreign_org_is_rejected_even_when_the_bot_matches() {
        let (org, bot, foreign) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(9));
        assert!(!fragment_row_in_scope(foreign, bot, org, bot));
    }

    #[test]
    fn a_foreign_bot_is_rejected_even_when_the_org_matches() {
        let (org, bot, foreign) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(9));
        assert!(!fragment_row_in_scope(org, foreign, org, bot));
    }

    #[test]
    fn a_nil_caller_scope_never_matches_a_real_tenant_row() {
        let (org, bot) = (Uuid::from_u128(1), Uuid::from_u128(2));
        assert!(!fragment_row_in_scope(org, bot, Uuid::nil(), Uuid::nil()));
    }
}
