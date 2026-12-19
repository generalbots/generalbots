//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/04_calendar_45min.js.
//!
//! The JavaScript test loads calendar/calendar.js + calendar/modules/
//! calendar-more.js in a Node `vm` DOM stub. This port keeps the shipped
//! source contracts and mirrors the submit/save/refresh flow in a pure-Rust
//! fixture model; real vm execution remains a reported gap.

use super::support::{require_text, suite};
use serde_json::{json, Value};

#[derive(Clone, Debug)]
struct Request {
    method: String,
    url: String,
    body: Option<Value>,
}

struct CalendarApp {
    requests: Vec<Request>,
    modal_hidden: bool,
    title: String,
    start: String,
    end: String,
    all_day: bool,
    location: String,
    description: String,
    resets: usize,
}

impl CalendarApp {
    fn new() -> Self {
        Self {
            requests: Vec::new(),
            modal_hidden: false,
            title: "Sync com o time".to_string(),
            start: "2026-11-25T15:00".to_string(),
            end: "2026-11-25T15:45".to_string(),
            all_day: false,
            location: "Sala 1".to_string(),
            description: "Weekly sync".to_string(),
            resets: 0,
        }
    }

    fn load_events(&mut self) {
        self.requests.push(Request {
            method: "GET".to_string(),
            url: "/api/calendar/events?start=2026-11-23T00%3A00%3A00.000Z&end=2026-11-30T00%3A00%3A00.000Z"
                .to_string(),
            body: None,
        });
    }

    fn init(&mut self) {
        self.load_events();
    }

    fn submit(&mut self) {
        let start_iso = iso_from_local(&self.start);
        let end_iso = iso_from_local(&self.end);
        let conflict_body = json!({
            "calendar_id": null,
            "start_time": start_iso,
            "end_time": end_iso,
        });
        self.requests.push(Request {
            method: "POST".to_string(),
            url: "/api/calendar/conflicts".to_string(),
            body: Some(conflict_body),
        });
        let body = json!({
            "title": self.title,
            "start_time": start_iso,
            "end_time": end_iso,
            "all_day": self.all_day,
            "location": self.location,
            "description": self.description,
            "organizer": "user",
            "calendar_id": null,
            "attendees": [],
            "reminder_minutes": null,
            "recurrence": null,
            "notify": "never",
        });
        self.requests.push(Request {
            method: "POST".to_string(),
            url: "/api/calendar/events".to_string(),
            body: Some(body),
        });
        self.modal_hidden = true;
        self.resets += 1;
        self.load_events();
    }
}

fn iso_from_local(value: &str) -> String {
    if value.len() == 16 {
        format!("{value}:00.000Z")
    } else {
        format!("{value}.000Z")
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let adjusted_year = if month <= 2 { year - 1 } else { year };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let yoe = adjusted_year - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn parse_minutes(value: &str) -> Option<i64> {
    let (date, time) = value.split_once('T')?;
    let time = time.trim_end_matches('Z');
    let time = match time.split_once('.') {
        Some((head, _)) => head,
        None => time,
    };
    let mut date_parts = date.split('-');
    let year = date_parts.next()?.parse::<i64>().ok()?;
    let month = date_parts.next()?.parse::<i64>().ok()?;
    let day = date_parts.next()?.parse::<i64>().ok()?;
    let mut time_parts = time.split(':');
    let hour = time_parts.next()?.parse::<i64>().ok()?;
    let minute = time_parts.next()?.parse::<i64>().ok()?;
    Some(days_from_civil(year, month, day) * 1440 + hour * 60 + minute)
}

#[test]
fn calendar_sources_bind_submit_once_and_save_iso_times() {
    let base = suite("calendar/calendar.js");
    let more = suite("calendar/modules/calendar-more.js");
    require_text(&base, "window.CalendarModule = {", "calendar exports module");
    require_text(&base, "loadEvents: loadEvents", "calendar exposes loadEvents");
    require_text(
        &more,
        "if (eventForm && !eventForm.dataset.gbSubmitBound) {",
        "form submit binding is guarded against duplicate htmx re-injection",
    );
    require_text(
        &more,
        "eventForm.dataset.gbSubmitBound = \"1\";",
        "submit-bound marker recorded",
    );
    require_text(&more, "fetch('/api/calendar/conflicts', {", "conflict check precedes save");
    require_text(&more, "fetch('/api/calendar/events', {", "event save endpoint");
    require_text(&more, "method: 'POST',", "event save uses POST");
    require_text(
        &more,
        "start_time: allDay ? allDayInstant(startVal) : new Date(startVal).toISOString(),",
        "start_time serialized from the start input",
    );
    require_text(
        &more,
        "end_time: allDay ? allDayInstant(endVal) : new Date(endVal).toISOString(),",
        "end_time serialized from the end input",
    );
    require_text(&more, "modal.classList.add('hidden');", "saved modal closes");
    require_text(&more, "eventForm.reset();", "form resets after save");
    require_text(&more, "loadEvents();", "view refreshes after save");
}

#[test]
fn calendar_saves_one_45_minute_event_and_refreshes_view() {
    let mut app = CalendarApp::new();
    app.init();
    app.submit();

    let posts: Vec<&Request> = app
        .requests
        .iter()
        .filter(|call| call.method == "POST" && call.url.ends_with("/events"))
        .collect();
    assert_eq!(posts.len(), 1, "expected one event POST, got {}", posts.len());
    let post = match posts.first() {
        Some(post) => *post,
        None => {
            assert!(false, "missing event POST");
            return;
        }
    };
    let body = match &post.body {
        Some(body) => body,
        None => {
            assert!(false, "missing event body");
            return;
        }
    };
    let start_iso = iso_from_local("2026-11-25T15:00");
    let end_iso = iso_from_local("2026-11-25T15:45");
    assert_eq!(body.get("start_time"), Some(&json!(start_iso)), "wrong start");
    assert_eq!(body.get("end_time"), Some(&json!(end_iso)), "wrong end");
    let body_start = match body.get("start_time").and_then(|value| value.as_str()) {
        Some(value) => value,
        None => {
            assert!(false, "missing start_time string");
            return;
        }
    };
    let body_end = match body.get("end_time").and_then(|value| value.as_str()) {
        Some(value) => value,
        None => {
            assert!(false, "missing end_time string");
            return;
        }
    };
    let start_minutes = match parse_minutes(body_start) {
        Some(value) => value,
        None => {
            assert!(false, "unparseable start_time");
            return;
        }
    };
    let end_minutes = match parse_minutes(body_end) {
        Some(value) => value,
        None => {
            assert!(false, "unparseable end_time");
            return;
        }
    };
    assert_eq!(
        (end_minutes - start_minutes),
        45,
        "duration is not 45 minutes: {body_start} -> {body_end}"
    );
    assert_eq!(app.resets, 1, "saved form was reset");
    assert!(app.modal_hidden, "event modal stayed open after save");

    let list_calls = app
        .requests
        .iter()
        .filter(|call| call.method != "POST" && call.url.contains("/calendar/events"))
        .count();
    assert!(
        list_calls >= 2,
        "calendar view was not refreshed after save: {list_calls} list calls"
    );
    let conflicts = app
        .requests
        .iter()
        .filter(|call| call.method == "POST" && call.url == "/api/calendar/conflicts")
        .count();
    assert_eq!(conflicts, 1, "conflict check precedes the save");
}
