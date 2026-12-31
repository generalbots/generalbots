use super::*;
use crate::conflicts::html_escape;
use botschema::{calendar_events, calendars};

#[derive(Debug, Deserialize, Default)]
pub struct EventsQuery {
    pub calendar_id: Option<Uuid>,
    pub start: Option<DateTime<Utc>>,
    pub end: Option<DateTime<Utc>>,
    pub view: Option<String>,
}

pub async fn ui_events_list(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Query(query): Query<EventsQuery>,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        let now = Utc::now();
        let start = query.start.unwrap_or(now);
        let end = query.end.unwrap_or(now + Duration::days(30));

        let mut db_query = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .filter(calendar_events::start_time.ge(start))
            .filter(calendar_events::start_time.le(end))
            .into_boxed();

        if let Some(calendar_id) = query.calendar_id {
            db_query = db_query.filter(calendar_events::calendar_id.eq(calendar_id));
        }

        db_query = db_query.order(calendar_events::start_time.asc());

        db_query
            .select((
                calendar_events::id,
                calendar_events::title,
                calendar_events::description,
                calendar_events::location,
                calendar_events::start_time,
                calendar_events::end_time,
                calendar_events::all_day,
                calendar_events::color,
                calendar_events::status,
                calendar_events::visibility,
                calendar_events::owner_id,
                calendar_events::metadata,
            ))
            .load::<(
                Uuid,
                String,
                Option<String>,
                Option<String>,
                DateTime<Utc>,
                DateTime<Utc>,
                bool,
                Option<String>,
                String,
                String,
                Uuid,
                serde_json::Value,
            )>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    match result {
        Some(events) if !events.is_empty() => {
            let items: String = events
                .iter()
                .filter(
                    |(_, _, _, _, _, _, _, _, _, visibility, owner_id, metadata)| {
                        crate::access::event_parts_visible_to(
                            visibility,
                            *owner_id,
                            metadata,
                            &caller,
                        )
                    },
                )
                .map(|(id, title, _desc, location, start, end, all_day, color, _status, ..)| {
                    let event_color = color.clone().unwrap_or_else(|| "#3b82f6".to_string());
                    let location_text = location.clone().unwrap_or_else(String::new);
                    let time_str = if *all_day {
                        "All day".to_string()
                    } else {
                        format!("{} - {}", start.format("%H:%M"), end.format("%H:%M"))
                    };
                    let date_str = start.format("%b %d").to_string();

                    format!(
                        r##"<div class="event-item" data-id="{}" style="border-left: 4px solid {};"
hx-get="/api/ui/calendar/events/{}" hx-target="#event-detail" hx-swap="innerHTML">
<div class="event-date">{}</div>
<div class="event-content">
<span class="event-title">{}</span>
<span class="event-time">{}</span>
{}</div>
</div>"##,
                        id,
                        html_escape(&event_color),
                        id,
                        date_str,
                        html_escape(&title),
                        time_str,
                        if location_text.is_empty() {
                            String::new()
                        } else {
                            format!(r##"<span class="event-location">{}</span>"##, html_escape(&location_text))
                        }
                    )
                })
                .collect();

            Html(format!(r##"<div class="events-list">{}</div>"##, items))
        }
        _ => Html(
            r##"<div class="empty-state">
<p>No events found</p>
<button class="btn btn-primary" hx-get="/api/ui/calendar/new-event" hx-target="#modal-content">
Create Event
</button>
</div>"##
                .to_string(),
        ),
    }
}

pub async fn ui_event_detail(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
    Path(id): Path<Uuid>,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .find(id)
            .select((
                calendar_events::id,
                calendar_events::title,
                calendar_events::description,
                calendar_events::location,
                calendar_events::start_time,
                calendar_events::end_time,
                calendar_events::all_day,
                calendar_events::color,
                calendar_events::status,
                calendar_events::attendees,
                calendar_events::visibility,
                calendar_events::owner_id,
                calendar_events::metadata,
            ))
            .first::<(
                Uuid,
                String,
                Option<String>,
                Option<String>,
                DateTime<Utc>,
                DateTime<Utc>,
                bool,
                Option<String>,
                String,
                serde_json::Value,
                String,
                Uuid,
                serde_json::Value,
            )>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    match result {
        Some((
            id,
            title,
            desc,
            location,
            start,
            end,
            all_day,
            color,
            status,
            attendees,
            visibility,
            owner_id,
            metadata,
        )) if crate::access::event_parts_visible_to(
            &visibility,
            owner_id,
            &metadata,
            &caller,
        ) => {
            let description = desc.unwrap_or_else(|| "No description".to_string());
            let location_text = location.unwrap_or_else(|| "No location".to_string());
            let event_color = color.unwrap_or_else(|| "#3b82f6".to_string());

            let time_str = if all_day {
                format!("{} (All day)", start.format("%B %d, %Y"))
            } else {
                format!(
                    "{} - {}",
                    start.format("%B %d, %Y %H:%M"),
                    end.format("%H:%M")
                )
            };

            let attendees_list: Vec<String> =
                serde_json::from_value(attendees).unwrap_or_else(|error| {
                    log::warn!("Failed to parse calendar attendees: {error}");
                    Vec::new()
                });
            let attendees_html = if attendees_list.is_empty() {
                "<p>No attendees</p>".to_string()
            } else {
                attendees_list
                    .iter()
                    .map(|a| {
                        format!(
                            r##"<span class="attendee-badge">{}</span>"##,
                            html_escape(a)
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("")
            };

            Html(format!(
                r##"<div class="event-detail-card">
<div class="detail-header" style="border-left: 4px solid {};">
<h3>{}</h3>
<span class="status-badge status-{}">{}</span>
</div>
<div class="detail-section">
<div class="detail-item">
<label>When</label>
<span>{}</span>
</div>
<div class="detail-item">
<label>Where</label>
<span>{}</span>
</div>
</div>
<div class="detail-section">
<h4>Description</h4>
<p>{}</p>
</div>
<div class="detail-section">
<h4>Attendees</h4>
<div class="attendees-list">{}</div>
</div>
<div class="detail-actions">
<button class="btn btn-primary" hx-get="/api/ui/calendar/events/{}/edit" hx-target="#modal-content">Edit</button>
<button class="btn btn-danger" hx-delete="/api/calendar/events/{}" hx-swap="none" hx-confirm="Delete this event?">Delete</button>
</div>
</div>"##,
                html_escape(&event_color),
                html_escape(&title),
                html_escape(&status),
                html_escape(&status),
                time_str,
                html_escape(&location_text),
                html_escape(&description),
                attendees_html,
                id,
                id
            ))
        }
        _ => Html(
            r##"<div class="empty-state">
<p>Event not found</p>
</div>"##
                .to_string(),
        ),
    }
}

const DEFAULT_CALENDAR_COLOR: &str = "#3b82f6";

/// Whether `value` is a plain CSS hex color literal (`#RGB`, `#RGBA`,
/// `#RRGGBB` or `#RRGGBBAA`).
fn valid_hex_color(value: &str) -> bool {
    let bytes = value.as_bytes();
    matches!(bytes.len(), 4 | 5 | 7 | 9)
        && bytes[0] == b'#'
        && bytes[1..].iter().all(|byte| byte.is_ascii_hexdigit())
}

/// A calendar color is user data interpolated into a `style` attribute.
/// Accept only a hex literal so a quote or `;` cannot escape the declaration,
/// and fall back to the default for anything else (#3625).
pub(crate) fn safe_calendar_color(value: Option<&str>) -> String {
    match value.map(str::trim) {
        Some(color) if valid_hex_color(color) => color.to_string(),
        _ => DEFAULT_CALENDAR_COLOR.to_string(),
    }
}

/// One row of the calendars sidebar. The name is stored verbatim from
/// `CreateCalendarRequest`, so it must be escaped before it reaches the
/// fragment; the color is validated instead of escaped because it is CSS
/// (#3625).
fn render_calendar_item(
    id: Uuid,
    name: &str,
    color: Option<&str>,
    visible: bool,
    primary: bool,
) -> String {
    let checked = if visible { "checked" } else { "" };
    let primary_badge = if primary {
        r##"<span class="primary-badge">Primary</span>"##
    } else {
        ""
    };

    format!(
        r##"<div class="calendar-item" data-calendar-id="{}">
<input type="checkbox" class="calendar-checkbox" {}
hx-put="/api/calendar/calendars/{}"
hx-vals='{{"is_visible": {}}}'
hx-swap="none" />
<span class="calendar-color" style="background: {};"></span>
<span class="calendar-name">{}</span>
{}
</div>"##,
        id,
        checked,
        id,
        !visible,
        safe_calendar_color(color),
        html_escape(name),
        primary_badge
    )
}

pub async fn ui_calendars_sidebar(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
) -> Html<String> {
    let pool = state.clone();
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        calendars::table
            .filter(calendars::org_id.eq(org_id))
            .filter(calendars::bot_id.eq(bot_id))
            .order(calendars::is_primary.desc())
            .select((
                calendars::id,
                calendars::org_id,
                calendars::bot_id,
                calendars::name,
                calendars::color,
                calendars::is_visible,
                calendars::is_primary,
            ))
            .load::<(Uuid, Uuid, Uuid, String, Option<String>, bool, bool)>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    match result {
        Some(cals) if !cals.is_empty() => {
            let items: String = cals
                .iter()
                .filter(|(_, row_org, row_bot, ..)| {
                    fragment_row_in_scope(*row_org, *row_bot, org_id, bot_id)
                })
                .map(|(id, _, _, name, color, visible, primary)| {
                    render_calendar_item(*id, name, color.as_deref(), *visible, *primary)
                })
                .collect();

            Html(format!(
                r##"<div class="calendars-sidebar">
<div class="sidebar-header">
<h4>My Calendars</h4>
<button class="btn-icon" hx-get="/api/ui/calendar/new-calendar" hx-target="#modal-content">+</button>
</div>
<div class="calendars-list">{}</div>
</div>"##,
                items
            ))
        }
        _ => Html(
            r##"<div class="calendars-sidebar">
<div class="sidebar-header">
<h4>My Calendars</h4>
<button class="btn-icon" hx-get="/api/ui/calendar/new-calendar" hx-target="#modal-content">+</button>
</div>
<div class="empty-state">
<p>No calendars yet</p>
</div>
</div>"##
            .to_string(),
        ),
    }
}

pub async fn ui_upcoming_events(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        let now = Utc::now();
        let end = now + Duration::days(7);

        calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
            .filter(calendar_events::start_time.ge(now))
            .filter(calendar_events::start_time.le(end))
            .order(calendar_events::start_time.asc())
            .limit(5)
            .select((
                calendar_events::id,
                calendar_events::org_id,
                calendar_events::bot_id,
                calendar_events::title,
                calendar_events::start_time,
                calendar_events::color,
                calendar_events::visibility,
                calendar_events::owner_id,
                calendar_events::metadata,
            ))
            .load::<(
                Uuid,
                Uuid,
                Uuid,
                String,
                DateTime<Utc>,
                Option<String>,
                String,
                Uuid,
                serde_json::Value,
            )>(&mut conn)
            .ok()
    })
    .await
    .ok()
    .flatten();

    match result {
        Some(events) if !events.is_empty() => {
            let items: String = events
                .iter()
                .filter(|(_, row_org, row_bot, ..)| {
                    fragment_row_in_scope(*row_org, *row_bot, org_id, bot_id)
                })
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
                .map(|(id, _, _, title, start, color, ..)| {
                    let event_color = color.clone().unwrap_or_else(|| "#3b82f6".to_string());
                    let time_str = start.format("%b %d, %H:%M").to_string();

                    format!(
                        r##"<div class="upcoming-event" hx-get="/api/ui/calendar/events/{}" hx-target="#event-detail">
<div class="upcoming-color" style="background: {};"></div>
<div class="upcoming-info">
<span class="upcoming-title">{}</span>
<span class="upcoming-time">{}</span>
</div>
</div>"##,
                        id, html_escape(&event_color), html_escape(title), html_escape(&time_str)
                    )
                })
                .collect();

            Html(format!(r##"<div class="upcoming-list">{}</div>"##, items))
        }
        _ => Html(
            r##"<div class="upcoming-event">
<div class="upcoming-color" style="background: #94a3b8;"></div>
<div class="upcoming-info">
<span class="upcoming-title">No upcoming events</span>
<span class="upcoming-time">Create your first event</span>
</div>
</div>"##
                .to_string(),
        ),
    }
}

pub async fn ui_events_count(
    headers: axum::http::HeaderMap,
    State(state): State<Arc<DbPool>>,
) -> Html<String> {
    let pool = state.clone();
    let caller = crate::access::CallerIdentity::from_headers(&headers);
    let (org_id, bot_id) = scope_from_headers(&state, &headers);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().ok()?;

        let rows = calendar_events::table
            .filter(calendar_events::org_id.eq(org_id))
            .filter(calendar_events::bot_id.eq(bot_id))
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

#[cfg(test)]
mod escaping_tests {
    use super::*;

    fn fragment(name: &str, color: Option<&str>) -> String {
        render_calendar_item(Uuid::nil(), name, color, true, false)
    }

    #[test]
    fn calendar_name_cannot_inject_markup() {
        let html = fragment("<img src=x onerror=alert(1)>", None);
        assert!(
            !html.contains("<img"),
            "raw name reached the fragment: {html}"
        );
        assert!(
            html.contains("&lt;img src=x onerror=alert(1)&gt;"),
            "escaped name missing: {html}"
        );
    }

    #[test]
    fn calendar_color_cannot_break_out_of_the_style_attribute() {
        let html = fragment("Team", Some("\"></span><script>alert(1)</script>"));
        assert!(
            !html.contains("<script"),
            "raw color reached the fragment: {html}"
        );
        assert!(
            html.contains("background: #3b82f6;"),
            "unsafe color was not replaced by the default: {html}"
        );
    }

    #[test]
    fn valid_hex_colors_are_kept_and_bad_ones_refused() {
        assert_eq!(safe_calendar_color(Some("#A1B2C3")), "#A1B2C3");
        assert_eq!(safe_calendar_color(Some("#abc")), "#abc");
        assert_eq!(safe_calendar_color(Some("#12345678")), "#12345678");
        assert_eq!(safe_calendar_color(Some("red")), DEFAULT_CALENDAR_COLOR);
        assert_eq!(
            safe_calendar_color(Some("red;background:url(x)")),
            DEFAULT_CALENDAR_COLOR
        );
        assert_eq!(safe_calendar_color(None), DEFAULT_CALENDAR_COLOR);
        assert!(!valid_hex_color("#12345"));
        assert!(!valid_hex_color(" #123456"));
    }

    #[test]
    fn a_normal_calendar_still_renders_its_controls() {
        let html = fragment("Team", Some("#3b82f6"));
        assert!(html.contains("class=\"calendar-item\""));
        assert!(html.contains("hx-put=\"/api/calendar/calendars/"));
        assert!(html.contains("<span class=\"calendar-name\">Team</span>"));
    }
}
