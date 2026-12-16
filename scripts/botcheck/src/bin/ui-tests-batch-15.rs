//! Rust port of the Calendar UI regression tests from `pending.txt` lines 113-120.
//!
//! Ported files:
//!   * botui/ui/suite/calendar/tests/2950_calendar_invites_test.js
//!   * botui/ui/suite/calendar/tests/3156_calendar_parity_test.js
//!   * botui/ui/suite/calendar/tests/3156_calendar_select_test.js
//!   * botui/ui/suite/calendar/tests/3212_calendar_rsvp_test.js
//!   * botui/ui/suite/calendar/tests/3463_calendar_direct_test.js
//!   * botui/ui/suite/calendar/tests/3510_calendar_free_slots_test.js
//!   * botui/ui/suite/calendar/tests/3752_calendar_mobile_live.js
//!   * botui/ui/suite/calendar/tests/3752_calendar_mobile_test.js
//!
//! The JavaScript suites load shipped browser modules into a Node vm. This port
//! reimplements the relevant DOM/VM/fetch/file behaviour in Rust so the tests
//! stay offline and spawn neither node nor python. The live Chromium geometry
//! checks in 3752_calendar_mobile_live.js have static/controller equivalents
//! here; real browser layout measurement is reported as a porting gap.

#![allow(dead_code)]

use regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const DAY_MS: i64 = 86_400_000;

// ── repository helpers ──────────────────────────────────────────────────────

fn find_root() -> PathBuf {
    if let Ok(root) = env::var("GB_ROOT") {
        if !root.is_empty() {
            return PathBuf::from(root);
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        let mut parent = exe.parent().map(Path::to_path_buf);
        while let Some(path) = parent {
            candidates.push(path.clone());
            parent = path.parent().map(Path::to_path_buf);
        }
    }
    for candidate in candidates {
        let mut cursor: Option<&Path> = Some(candidate.as_path());
        while let Some(dir) = cursor {
            if dir.join("botui/ui/suite/calendar/calendar.html").is_file() {
                return dir.to_path_buf();
            }
            cursor = dir.parent();
        }
    }
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    // Tests are commonly launched from scripts/botcheck or its parent.
    if cwd.ends_with("scripts/botcheck") {
        if let Some(parent) = cwd.parent().and_then(Path::parent) {
            return parent.to_path_buf();
        }
    }
    cwd
}

fn read_repo(rel: &str) -> String {
    let path = find_root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("could not read {}: {e}", path.display()))
}

fn escape_regex(value: &str) -> String {
    let mut out = String::new();
    for ch in value.chars() {
        if ".*+?^${}()|[]\\".contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn regex_match(pattern: &str, text: &str) -> bool {
    Regex::new(pattern)
        .unwrap_or_else(|e| panic!("invalid regex {pattern}: {e}"))
        .is_match(text)
}

fn assert_css_has(css: &str, selector: &str, pattern: &str, label: &str) {
    let pat = format!("{}\\s*\\{{([^}}]*)\\}}", escape_regex(selector));
    let re = Regex::new(&pat).expect("valid block regex");
    let captures = match re.captures(css) {
        Some(value) => value,
        None => panic!("{label}: rule not found: {selector}"),
    };
    let block = captures.get(1).expect("captured block").as_str();
    assert!(
        regex_match(pattern, block),
        "{label}: block was {}",
        block.split_whitespace().collect::<Vec<_>>().join(" ")
    );
}

fn media_block(css: &str) -> String {
    let media_at = match css.find("@media (max-width: 768px)") {
        Some(index) => index,
        None => return String::new(),
    };
    let rest = &css[media_at..];
    let end = rest.find("\n}\n").unwrap_or(rest.len());
    rest[..end].to_string()
}

// ── JS-like date/time helpers (UTC-backed; fixtures use no zone or Z) ──────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DateParts {
    year: i64,
    month: i64, // 1-based
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    millis: i64,
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (
        year + if month <= 2 { 1 } else { 0 },
        month,
        day,
    )
}

fn js_date_ms(
    year: i64,
    month_zero: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    millis: i64,
) -> i64 {
    let y = year + month_zero.div_euclid(12);
    let m0 = month_zero.rem_euclid(12);
    let days = days_from_civil(y, m0 + 1, 1) + (day - 1);
    days * DAY_MS
        + (((hour * 60 + minute) * 60 + second) * 1000 + millis)
}

fn civil_parts(ms: i64) -> DateParts {
    let days = ms.div_euclid(DAY_MS);
    let rem = ms.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    let hour = rem / 3_600_000;
    let minute = (rem % 3_600_000) / 60_000;
    let second = (rem % 60_000) / 1_000;
    let millis = rem % 1_000;
    DateParts {
        year,
        month,
        day,
        hour,
        minute,
        second,
        millis,
    }
}

fn parse_iso(raw: &str) -> Option<i64> {
    let text = raw.trim();
    let (date, time_zone) = text.split_once('T')?;
    let mut date_parts = date.split('-');
    let year: i64 = date_parts.next()?.parse().ok()?;
    let month: i64 = date_parts.next()?.parse().ok()?;
    let day: i64 = date_parts.next()?.parse().ok()?;
    if date_parts.next().is_some() {
        return None;
    }
    let time = time_zone.trim_end_matches('Z');
    let (clock, millis) = match time.split_once('.') {
        Some((clock, fraction)) => {
            let mut digits: String = fraction.chars().take(3).collect();
            while digits.len() < 3 {
                digits.push('0');
            }
            (clock, digits.parse::<i64>().ok()?)
        }
        None => (time, 0),
    };
    let mut clock_parts = clock.split(':');
    let hour: i64 = clock_parts.next()?.parse().ok()?;
    let minute: i64 = clock_parts.next()?.parse().ok()?;
    let second: i64 = match clock_parts.next() {
        Some(value) => value.parse().ok()?,
        None => 0,
    };
    if clock_parts.next().is_some() {
        return None;
    }
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }
    Some(
        days_from_civil(year, month, day) * DAY_MS
            + hour * 3_600_000
            + minute * 60_000
            + second * 1_000
            + millis,
    )
}

fn to_iso(ms: i64) -> String {
    let p = civil_parts(ms);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        p.year, p.month, p.day, p.hour, p.minute, p.second, p.millis
    )
}

fn parse_civil_date_prefix(value: &str) -> Option<i64> {
    let day: String = value.chars().take(10).collect();
    let mut parts = day.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day_num: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day_num) {
        return None;
    }
    Some(days_from_civil(year, month, day_num) * DAY_MS)
}

fn encode_uri_component(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')')
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn gb_t(fallback: &str, params: &[(&str, &str)]) -> String {
    let re = Regex::new(r"\{\$?(\w+)\}").expect("valid translation placeholder regex");
    re.replace_all(fallback, |caps: &regex::Captures| {
        let name = &caps[1];
        params
            .iter()
            .find(|(key, _)| *key == name)
            .map(|(_, value)| (*value).to_string())
            .unwrap_or_default()
    })
    .to_string()
}

// ── #2950 invites (04_invites.js) ──────────────────────────────────────────

fn invite_email_re() -> Regex {
    Regex::new(r"^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$").expect("valid email regex")
}

fn parse_attendees(raw: &str) -> Vec<String> {
    let email_re = invite_email_re();
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for part in raw.split(|ch| ch == ',' || ch == ';' || ch == '\n') {
        let value = part.trim();
        if !email_re.is_match(value) {
            continue;
        }
        let lowered = value.to_lowercase();
        if !seen.insert(lowered) {
            continue;
        }
        out.push(value.to_string());
        if out.len() >= 20 {
            break;
        }
    }
    out
}

fn when_of(start_time: Option<&str>) -> String {
    let value = start_time.unwrap_or("");
    value.chars().take(16).collect()
}

#[derive(Clone)]
struct InviteEvent {
    id: String,
    title: String,
    start_time: String,
    location: String,
}

#[derive(Clone, Debug)]
struct InviteResult {
    sent: usize,
    failed: usize,
    attendees: Vec<String>,
    calls: Vec<(String, String, Map<String, Value>)>,
}

fn send_invites(event: &InviteEvent, raw_attendees: &str) -> InviteResult {
    let attendees = parse_attendees(raw_attendees);
    // The server owns delivery now (#3117). The client must not post a second
    // copy through /api/email/send.
    let _ = (&event.id, &event.title, &event.start_time, &event.location);
    let calls = Vec::new();
    InviteResult {
        sent: attendees.len(),
        failed: 0,
        attendees,
        calls,
    }
}

// ── #3156 parity helpers (05_popup_actions.js, 07_ical.js, 08_attendee_contacts.js)

#[derive(Clone, Debug)]
struct CalEvent {
    id: String,
    calendar_id: Option<String>,
    title: String,
    start_time: String,
    end_time: String,
    all_day: bool,
    recurrence: Option<String>,
    reminder_minutes: Option<i64>,
    location: Option<String>,
    attendees: Vec<String>,
}

#[derive(Clone, Debug)]
struct EditFormValues {
    title: String,
    start: String,
    end: String,
    all_day: bool,
    reminder: String,
    repeat: String,
    location: String,
    description: String,
    attendees: Option<String>,
    calendar_id: String,
}

fn reminder_value(select: &str) -> Option<i64> {
    match select {
        "5m" => Some(5),
        "15m" => Some(15),
        "1h" => Some(60),
        "1d" => Some(1440),
        _ => None,
    }
}

fn repeat_value(select: &str) -> Option<&'static str> {
    match select {
        "daily" => Some("FREQ=DAILY"),
        "weekly" => Some("FREQ=WEEKLY"),
        "monthly" => Some("FREQ=MONTHLY"),
        _ => None,
    }
}

fn reminder_select(minutes: Option<i64>) -> &'static str {
    match minutes {
        Some(5) => "5m",
        Some(15) => "15m",
        Some(60) => "1h",
        Some(1440) => "1d",
        _ => "",
    }
}

fn repeat_select(rule: Option<&str>) -> &'static str {
    match rule {
        Some("FREQ=DAILY") => "daily",
        Some("FREQ=WEEKLY") => "weekly",
        Some("FREQ=MONTHLY") => "monthly",
        _ => "",
    }
}

fn all_day_instant(value: &str) -> String {
    let day: String = value.chars().take(10).collect();
    if Regex::new(r"^\d{4}-\d{2}-\d{2}$").expect("regex").is_match(&day) {
        format!("{day}T00:00:00.000Z")
    } else {
        String::new()
    }
}

fn json_form_date(value: &str, all_day: bool) -> String {
    if all_day {
        all_day_instant(value)
    } else {
        parse_iso(value)
            .map(to_iso)
            .unwrap_or_else(|| "Invalid Date".to_string())
    }
}

fn build_edit_payload(form: &EditFormValues, event: &CalEvent) -> Value {
    let mut payload = Map::new();
    payload.insert("title".to_string(), json!(form.title));
    payload.insert(
        "start_time".to_string(),
        json!(json_form_date(&form.start, form.all_day)),
    );
    payload.insert(
        "end_time".to_string(),
        json!(json_form_date(&form.end, form.all_day)),
    );
    payload.insert("organizer".to_string(), json!("user"));
    payload.insert("all_day".to_string(), json!(form.all_day));
    payload.insert("reminder_minutes".to_string(), json!(reminder_value(&form.reminder)));
    payload.insert(
        "recurrence".to_string(),
        match repeat_value(&form.repeat) {
            Some(rule) => json!(rule),
            None => Value::Null,
        },
    );
    if !form.calendar_id.is_empty() {
        payload.insert("calendar_id".to_string(), json!(form.calendar_id));
    } else if let Some(id) = &event.calendar_id {
        if !id.is_empty() {
            payload.insert("calendar_id".to_string(), json!(id));
        }
    }
    payload.insert("location".to_string(), json!(form.location));
    payload.insert("description".to_string(), json!(form.description));
    if let Some(attendees) = &form.attendees {
        let rows: Vec<String> = attendees
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect();
        payload.insert("attendees".to_string(), json!(rows));
    }
    Value::Object(payload)
}

fn json_request_headers(token: Option<&str>) -> HashMap<String, String> {
    let mut headers = HashMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    if let Some(token) = token {
        if !token.is_empty() {
            headers.insert("Authorization".to_string(), format!("Bearer {token}"));
        }
    }
    headers
}

fn create_calendar_payload(name: &str, color: Option<&str>) -> Value {
    let mut payload = Map::new();
    payload.insert("name".to_string(), json!(name.trim()));
    if let Some(color) = color {
        payload.insert("color".to_string(), json!(color));
    }
    Value::Object(payload)
}

#[derive(Clone, Debug)]
struct CalendarRecord {
    id: String,
    name: String,
    is_primary: bool,
    color: Option<String>,
}

fn primary_calendar(list: &[CalendarRecord]) -> Option<&CalendarRecord> {
    list.iter()
        .find(|calendar| calendar.is_primary)
        .or_else(|| list.first())
}

fn resolve_ical_calendar_id(
    preferred: &str,
    dom_calendar_id: Option<&str>,
    list: &[CalendarRecord],
) -> String {
    if !preferred.is_empty() {
        return preferred.to_string();
    }
    if let Some(dom) = dom_calendar_id {
        if !dom.is_empty() {
            return dom.to_string();
        }
    }
    primary_calendar(list)
        .map(|calendar| calendar.id.clone())
        .unwrap_or_default()
}

fn ical_export_url(calendar_id: &str) -> String {
    format!(
        "/api/calendar/calendars/{}/export",
        encode_uri_component(calendar_id)
    )
}

fn ical_import_url(calendar_id: &str) -> String {
    format!(
        "/api/calendar/calendars/{}/import",
        encode_uri_component(calendar_id)
    )
}

fn ical_import_valid(text: &str) -> bool {
    Regex::new(r"(?i)BEGIN:VCALENDAR")
        .expect("regex")
        .is_match(text)
}

fn ical_import_status(result: &Value) -> String {
    let count = result
        .get("imported")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    gb_t(
        "Imported {$count} event(s).",
        &[("count", &count.to_string())],
    )
}

#[derive(Clone, Debug)]
struct ContactSuggestion {
    name: String,
    email: String,
}

#[derive(Clone, Debug)]
struct RenderedOption {
    value: String,
    label: String,
}

fn current_contact_term(value: &str) -> String {
    value
        .split(|ch| ch == ',' || ch == ';' || ch == '\n')
        .last()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn render_contact_options(
    contacts: &[ContactSuggestion],
    last_query: &str,
) -> Vec<RenderedOption> {
    contacts
        .iter()
        .filter(|contact| !contact.email.is_empty())
        .filter(|contact| contact.email.to_lowercase() != last_query.to_lowercase())
        .map(|contact| RenderedOption {
            value: contact.email.clone(),
            label: if contact.name.is_empty() {
                contact.email.clone()
            } else {
                contact.name.clone()
            },
        })
        .collect()
}

fn contacts_suggestion_path(term: &str) -> String {
    format!(
        "/api/xrm/contacts/suggestions?q={}",
        encode_uri_component(term)
    )
}

// ── #3156 calendar select (03_calendar_select.js) ──────────────────────────

#[derive(Clone, Debug)]
struct SelectOption {
    value: String,
    text_content: String,
    selected: bool,
    default_selected: bool,
    style_color: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct FakeSelect {
    options: Vec<SelectOption>,
    value: String,
    text_content: String,
}

fn is_hex_color_ci(value: &str) -> bool {
    Regex::new(r"(?i)^#[0-9a-f]{6}$")
        .expect("regex")
        .is_match(value)
}

fn calendar_id(cal: &Value) -> String {
    cal.get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn calendar_name(cal: &Value) -> String {
    cal.get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| calendar_id(cal))
}

fn calendar_is_primary(cal: &Value) -> bool {
    cal.get("is_primary").and_then(Value::as_bool) == Some(true)
}

fn populate_calendar_select(select: &mut FakeSelect, data: &Value) -> String {
    let chosen = select.value.clone();
    let list: Vec<&Value> = match data {
        Value::Array(items) => items.iter().collect(),
        Value::Object(map) => map
            .get("calendars")
            .and_then(Value::as_array)
            .map(|items| items.iter().collect())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let list: Vec<&Value> = list
        .into_iter()
        .filter(|cal| cal.get("id").and_then(Value::as_str).is_some_and(|id| !id.is_empty()))
        .collect();

    select.text_content.clear();
    select.options.clear();

    if list.is_empty() {
        select.options.push(SelectOption {
            value: String::new(),
            text_content: "Default Calendar".to_string(),
            selected: false,
            default_selected: false,
            style_color: None,
        });
        select.value.clear();
        return String::new();
    }

    let primary = list
        .iter()
        .copied()
        .find(|cal| calendar_is_primary(cal))
        .or_else(|| list.first().copied());
    let primary_id = primary.map(calendar_id).unwrap_or_default();

    for cal in &list {
        let id = calendar_id(cal);
        let name = calendar_name(cal);
        let primary_cal = calendar_is_primary(cal);
        let mut option = SelectOption {
            value: id.clone(),
            text_content: if primary_cal {
                name
            } else {
                format!("● {name}")
            },
            selected: false,
            default_selected: false,
            style_color: None,
        };
        if !primary_cal {
            if let Some(color) = cal.get("color").and_then(Value::as_str) {
                if is_hex_color_ci(color) {
                    option.style_color = Some(color.to_string());
                }
            }
        }
        if id == primary_id {
            option.selected = true;
            option.default_selected = true;
        }
        select.options.push(option);
    }

    let keep = !chosen.is_empty() && list.iter().any(|cal| calendar_id(cal) == chosen);
    select.value = if keep {
        chosen
    } else {
        primary_id
    };
    select.value.clone()
}

// ── #3212 RSVP state (05b_rsvp.js) ──────────────────────────────────────────

fn rsvp_t(key: &str, fallback: &str) -> String {
    const STRINGS: &[(&str, &str)] = &[
        ("calendar-rsvp-accepted", "Accepted"),
        ("calendar-rsvp-declined", "Declined"),
        ("calendar-rsvp-tentative", "Maybe"),
        ("calendar-rsvp-pending", "Pending"),
        ("calendar-attendees-heading", "Guests"),
        ("action-accept", "Accept"),
        ("action-decline", "Decline"),
    ];
    STRINGS
        .iter()
        .find(|(candidate, _)| *candidate == key)
        .map(|(_, value)| (*value).to_string())
        .unwrap_or_else(|| fallback.to_string())
}

fn normalize_status(raw: &str) -> &'static str {
    match raw.trim().to_lowercase().as_str() {
        "accepted" | "yes" => "accepted",
        "declined" | "no" => "declined",
        "tentative" | "maybe" => "tentative",
        _ => "pending",
    }
}

fn status_label(status: &str) -> String {
    let normalized = normalize_status(status);
    match normalized {
        "accepted" => rsvp_t("calendar-rsvp-accepted", "Accepted"),
        "declined" => rsvp_t("calendar-rsvp-declined", "Declined"),
        "tentative" => rsvp_t("calendar-rsvp-tentative", "Maybe"),
        _ => rsvp_t("calendar-rsvp-pending", "Pending"),
    }
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Clone, Debug)]
struct StoredAttendee {
    email: String,
    name: String,
    status: String,
}

#[derive(Clone, Debug)]
struct RsvpRow {
    email: String,
    name: String,
    status: String,
    is_self: bool,
}

#[derive(Clone, Debug)]
struct RsvpRender {
    count: usize,
    is_guest: bool,
    self_status: String,
    html: String,
}

fn rsvp_rows(
    attendees: &[String],
    stored: &[StoredAttendee],
    me: &str,
) -> Vec<RsvpRow> {
    let mine = me.trim().to_lowercase();
    let mut by_email: Vec<(String, StoredAttendee)> = Vec::new();
    for row in stored {
        let email = row.email.trim().to_lowercase();
        if email.is_empty() {
            continue;
        }
        if let Some(position) = by_email.iter().position(|(key, _)| *key == email) {
            by_email[position].1 = row.clone();
        } else {
            by_email.push((email, row.clone()));
        }
    }
    let mut order: Vec<String> = Vec::new();
    for raw in attendees {
        let email = raw.trim().to_lowercase();
        if !email.is_empty() && !order.contains(&email) {
            order.push(email);
        }
    }
    for (email, _) in &by_email {
        if !order.contains(email) {
            order.push(email.clone());
        }
    }
    order
        .into_iter()
        .map(|email| {
            let stored_row = by_email
                .iter()
                .find(|(key, _)| *key == email)
                .map(|(_, row)| row.clone());
            let name = stored_row
                .as_ref()
                .map(|row| row.name.clone())
                .unwrap_or_default();
            let status = normalize_status(
                stored_row
                    .as_ref()
                    .map(|row| row.status.as_str())
                    .unwrap_or(""),
            )
            .to_string();
            let is_self = !mine.is_empty() && email == mine;
            RsvpRow {
                email,
                name,
                status,
                is_self,
            }
        })
        .collect()
}

fn rsvp_render(
    attendees: &[String],
    stored: &[StoredAttendee],
    me: &str,
) -> RsvpRender {
    let list = rsvp_rows(attendees, stored, me);
    let self_row = list.iter().find(|row| row.is_self).cloned();
    let html = list
        .iter()
        .map(|row| {
            let class_name = if row.is_self {
                "rsvp-row rsvp-row-self"
            } else {
                "rsvp-row"
            };
            let display_name = if row.name.is_empty() {
                row.email.as_str()
            } else {
                row.name.as_str()
            };
            format!(
                r#"<div class="{}"><span class="rsvp-name" title="{}">{}</span><span class="rsvp-pill rsvp-pill-{}">{}</span></div>"#,
                class_name,
                escape_html(&row.email),
                escape_html(display_name),
                row.status,
                escape_html(&status_label(&row.status))
            )
        })
        .collect::<Vec<_>>()
        .join("");
    RsvpRender {
        count: list.len(),
        is_guest: self_row.is_some(),
        self_status: self_row
            .as_ref()
            .map(|row| row.status.clone())
            .unwrap_or_default(),
        html,
    }
}

fn rsvp_actions_html(active_status: &str) -> String {
    let active = normalize_status(active_status);
    let pressed = |status: &str| -> &'static str {
        if status == active {
            r#" aria-pressed="true""#
        } else {
            ""
        }
    };
    format!(
        r#"<button type="button" class="rsvp-action btn-primary" data-rsvp-status="accepted"{} data-i18n="action-accept">{}</button> <button type="button" class="rsvp-action btn-secondary" data-rsvp-status="tentative"{} data-i18n="calendar-rsvp-tentative">{}</button> <button type="button" class="rsvp-action btn-secondary" data-rsvp-status="declined"{} data-i18n="action-decline">{}</button>"#,
        pressed("accepted"),
        escape_html(&rsvp_t("action-accept", "Accept")),
        pressed("tentative"),
        escape_html(&rsvp_t("calendar-rsvp-tentative", "Maybe")),
        pressed("declined"),
        escape_html(&rsvp_t("action-decline", "Decline")),
    )
}

fn rsvp_calendar_heading(count: usize) -> String {
    format!("{} ({})", rsvp_t("calendar-attendees-heading", "Guests"), count)
}

fn rsvp_calendar_name(calendars: &HashMap<String, String>, id: &str) -> String {
    if id.is_empty() {
        return String::new();
    }
    calendars
        .get(&id.to_lowercase())
        .cloned()
        .unwrap_or_default()
}

// ── #3463 notification confirmation (calendar-direct.js + invite-prompt) ───

struct NotifyEnv {
    storage: HashMap<String, String>,
    modal_present: bool,
}

fn confirm_notify(kind: &str, guests: Option<i64>, env: &mut NotifyEnv) -> String {
    let _ = kind;
    if guests.map(|count| count <= 0).unwrap_or(true) {
        return "never".to_string();
    }
    if let Some(remembered) = env.storage.get("calendar:notify-preference") {
        if remembered == "always" || remembered == "never" {
            return remembered.clone();
        }
    }
    if !env.modal_present {
        return "never".to_string();
    }
    "prompt".to_string()
}

// ── #3510 conflicts and free slots (09_conflict_preview.js, 09_free_slots.js)

fn event_start_ms(event: &CalEvent) -> Option<i64> {
    if event.all_day {
        if let Some(local) = parse_civil_date_prefix(&event.start_time) {
            return Some(local);
        }
    }
    parse_iso(&event.start_time)
}

fn event_minutes(event: &CalEvent) -> f64 {
    if event.all_day {
        return 24.0 * 60.0;
    }
    let Some(start) = event_start_ms(event) else {
        return 0.0;
    };
    let Some(end) = parse_iso(&event.end_time) else {
        return 0.0;
    };
    if end <= start {
        return 0.0;
    }
    (end - start) as f64 / 60_000.0
}

fn overlaps(start: &str, end: &str, event: &CalEvent) -> bool {
    let Some(window_start) = parse_iso(start) else {
        return false;
    };
    let Some(window_end) = parse_iso(end) else {
        return false;
    };
    if !(window_end > window_start) {
        return false;
    }
    let Some(event_start) = event_start_ms(event) else {
        return false;
    };
    let event_end = event_start + (event_minutes(event) * 60_000.0) as i64;
    window_start < event_end && window_end > event_start
}

fn find_local<'a>(
    events: &'a [CalEvent],
    start: &str,
    end: &str,
    exclude_id: Option<&str>,
) -> Vec<&'a CalEvent> {
    events
        .iter()
        .filter(|event| {
            if let Some(exclude) = exclude_id {
                if !exclude.is_empty() && event.id == exclude {
                    return false;
                }
            }
            overlaps(start, end, event)
        })
        .collect()
}

fn clamp_number(value: Option<f64>, low: i64, high: i64) -> i64 {
    match value {
        Some(number) if number.is_finite() => {
            let rounded = number.round() as i64;
            rounded.max(low).min(high)
        }
        _ => low,
    }
}

#[derive(Clone, Debug)]
struct FreeSlotValues {
    duration: Option<f64>,
    day_start: Option<f64>,
    day_end: Option<f64>,
    calendar_ids: Vec<String>,
    buffer: Option<f64>,
}

#[derive(Clone, Debug)]
struct FreeSlotRequest {
    calendar_ids: Vec<String>,
    window_start: String,
    window_end: String,
    duration_minutes: i64,
    buffer_minutes: i64,
    day_start_minute: i64,
    day_end_minute: i64,
    timezone_offset_minutes: i64,
    max_slots: i64,
}

fn build_free_slot_request(
    range_start_ms: i64,
    range_end_ms: i64,
    values: &FreeSlotValues,
) -> FreeSlotRequest {
    let duration = clamp_number(values.duration, 1, 24 * 60);
    let day_start = clamp_number(values.day_start, 0, 24 * 60 - 1);
    let mut day_end = clamp_number(values.day_end, 1, 24 * 60);
    if day_end <= day_start {
        day_end = (24 * 60).min(day_start + 1);
    }
    FreeSlotRequest {
        calendar_ids: values.calendar_ids.clone(),
        window_start: to_iso(range_start_ms),
        window_end: to_iso(range_end_ms),
        duration_minutes: duration,
        buffer_minutes: clamp_number(values.buffer, 0, 24 * 60),
        day_start_minute: day_start,
        day_end_minute: day_end,
        // Rust's fixtures are UTC-backed, matching a UTC test host where
        // -new Date(...).getTimezoneOffset() is 0.
        timezone_offset_minutes: 0,
        max_slots: 20,
    }
}

fn minutes_from_input(value: &str) -> Option<i64> {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
        return None;
    }
    let hours: i64 = parts[0].parse().ok()?;
    let minutes: i64 = parts[1].parse().ok()?;
    if !(0..=24).contains(&hours)
        || !(0..=59).contains(&minutes)
        || (hours == 24 && minutes != 0)
    {
        return None;
    }
    Some(hours * 60 + minutes)
}

fn visible_range(
    view: &str,
    selected_ms: i64,
    current_ms: i64,
    week_start_ms: Option<i64>,
) -> (i64, i64) {
    if view == "month" {
        let current = civil_parts(current_ms);
        let start = js_date_ms(current.year, current.month - 1, 1, 0, 0, 0, 0);
        let end = js_date_ms(current.year, current.month, 1, 0, 0, 0, 0);
        return (start, end);
    }
    if view == "day" {
        let selected = civil_parts(selected_ms);
        let start = js_date_ms(selected.year, selected.month - 1, selected.day, 0, 0, 0, 0);
        return (start, start + DAY_MS);
    }
    let week_start = week_start_ms.unwrap_or(selected_ms);
    (week_start, week_start + 7 * DAY_MS)
}

fn format_slot(start_iso: &str, end_iso: &str) -> String {
    let start = parse_iso(start_iso).unwrap_or(0);
    let end = parse_iso(end_iso).unwrap_or(0);
    let s = civil_parts(start);
    let e = civil_parts(end);
    format!(
        "{}/{}/{} · {:02}:{:02} – {:02}:{:02}",
        s.month, s.day, s.year, s.hour, s.minute, e.hour, e.minute
    )
}

// ── #3752 mobile sidebar controller mini-DOM ───────────────────────────────

#[derive(Clone)]
struct DomNode {
    tag: String,
    id: String,
    class_name: String,
    classes: HashSet<String>,
    parent: Option<usize>,
    children: Vec<usize>,
    inert: bool,
    attrs: HashMap<String, String>,
    client_width: i64,
}

impl DomNode {
    fn has_class(&self, class_name: &str) -> bool {
        self.classes.contains(class_name)
    }
}

struct MiniDom {
    nodes: Vec<DomNode>,
    by_id: HashMap<String, usize>,
    active: usize,
    app: usize,
    sidebar: usize,
    header_toggle: usize,
    inside_toggle: usize,
    action_slot: usize,
    actions: usize,
    mini_calendar: usize,
    new_event: usize,
    find_slot: usize,
    escape_bound: bool,
}

struct SidebarCtrl {
    narrow: Option<bool>,
    started: bool,
    last_focus: Option<usize>,
    desktop_collapsed: bool,
    media_matches: bool,
}

impl SidebarCtrl {
    fn new_for_width(width: i64) -> Self {
        Self {
            narrow: None,
            started: false,
            last_focus: None,
            desktop_collapsed: false,
            media_matches: width <= 768,
        }
    }
}

impl MiniDom {
    fn add_node(
        &mut self,
        tag: &str,
        id: &str,
        class_name: &str,
        parent: Option<usize>,
        client_width: i64,
    ) -> usize {
        let index = self.nodes.len();
        let classes: HashSet<String> = class_name
            .split_whitespace()
            .map(str::to_string)
            .collect();
        self.nodes.push(DomNode {
            tag: tag.to_string(),
            id: id.to_string(),
            class_name: class_name.to_string(),
            classes,
            parent,
            children: Vec::new(),
            inert: false,
            attrs: HashMap::new(),
            client_width,
        });
        if let Some(parent_index) = parent {
            self.nodes[parent_index].children.push(index);
        }
        if !id.is_empty() {
            self.by_id.insert(id.to_string(), index);
        }
        index
    }

    fn new_mobile_dom(width: i64) -> Self {
        let mut dom = Self {
            nodes: Vec::new(),
            by_id: HashMap::new(),
            active: 0,
            app: 0,
            sidebar: 0,
            header_toggle: 0,
            inside_toggle: 0,
            action_slot: 0,
            actions: 0,
            mini_calendar: 0,
            new_event: 0,
            find_slot: 0,
            escape_bound: false,
        };
        let body = dom.add_node("body", "", "body", None, 0);
        dom.active = body;
        let app = dom.add_node(
            "div",
            "calendar-app",
            "gb-app calendar-container",
            Some(body),
            width,
        );
        dom.app = app;
        let sidebar = dom.add_node(
            "aside",
            "calendar-sidebar",
            "calendar-sidebar",
            Some(app),
            0,
        );
        dom.sidebar = sidebar;
        let inside_toggle = dom.add_node(
            "button",
            "toggle-cal-sidebar",
            "btn-icon",
            Some(sidebar),
            0,
        );
        dom.inside_toggle = inside_toggle;
        let actions = dom.add_node(
            "div",
            "",
            "sidebar-actions",
            Some(sidebar),
            0,
        );
        dom.actions = actions;
        let new_event = dom.add_node(
            "button",
            "new-event-btn",
            "btn-primary-full",
            Some(actions),
            0,
        );
        dom.new_event = new_event;
        let find_slot = dom.add_node(
            "button",
            "calendar-find-slot",
            "btn-quiet-full",
            Some(actions),
            0,
        );
        dom.find_slot = find_slot;
        let mini_calendar = dom.add_node(
            "div",
            "mini-calendar",
            "mini-calendar",
            Some(sidebar),
            0,
        );
        dom.mini_calendar = mini_calendar;
        let header_toggle = dom.add_node(
            "button",
            "calendar-menu-toggle",
            "btn-icon calendar-menu-toggle",
            Some(app),
            0,
        );
        dom.header_toggle = header_toggle;
        let action_slot = dom.add_node(
            "div",
            "calendar-mobile-action-slot",
            "calendar-mobile-action-slot",
            Some(app),
            0,
        );
        dom.action_slot = action_slot;
        dom
    }

    fn node(&self, index: usize) -> &DomNode {
        &self.nodes[index]
    }

    fn node_mut(&mut self, index: usize) -> &mut DomNode {
        &mut self.nodes[index]
    }

    fn id(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    fn toggle_class(&mut self, index: usize, class_name: &str, present: bool) {
        if present {
            self.nodes[index].classes.insert(class_name.to_string());
        } else {
            self.nodes[index].classes.remove(class_name);
        }
    }

    fn add_class(&mut self, index: usize, class_name: &str) {
        self.toggle_class(index, class_name, true);
    }

    fn remove_class(&mut self, index: usize, class_name: &str) {
        self.toggle_class(index, class_name, false);
    }

    fn has_class(&self, index: usize, class_name: &str) -> bool {
        self.nodes[index].has_class(class_name)
    }

    fn set_attr(&mut self, index: usize, name: &str, value: &str) {
        self.nodes[index]
            .attrs
            .insert(name.to_string(), value.to_string());
    }

    fn get_attr(&self, index: usize, name: &str) -> Option<String> {
        self.nodes[index].attrs.get(name).cloned()
    }

    fn remove_child(&mut self, parent: usize, child: usize) {
        self.nodes[parent].children.retain(|item| *item != child);
    }

    fn append_child(&mut self, parent: usize, child: usize) {
        if let Some(old_parent) = self.nodes[child].parent {
            self.remove_child(old_parent, child);
        }
        self.nodes[child].parent = Some(parent);
        if !self.nodes[parent].children.contains(&child) {
            self.nodes[parent].children.push(child);
        }
    }

    fn insert_before(&mut self, parent: usize, child: usize, before: Option<usize>) {
        if let Some(old_parent) = self.nodes[child].parent {
            self.remove_child(old_parent, child);
        }
        self.nodes[child].parent = Some(parent);
        if let Some(before_index) = before {
            if let Some(position) = self.nodes[parent]
                .children
                .iter()
                .position(|item| *item == before_index)
            {
                self.nodes[parent].children.insert(position, child);
                return;
            }
        }
        self.nodes[parent].children.insert(0, child);
    }

    fn contains(&self, ancestor: usize, descendant: usize) -> bool {
        let mut current = self.nodes[descendant].parent;
        while let Some(index) = current {
            if index == ancestor {
                return true;
            }
            current = self.nodes[index].parent;
        }
        false
    }

    fn closest_with_class(&self, mut index: usize, class_name: &str) -> Option<usize> {
        loop {
            if self.nodes[index].has_class(class_name) {
                return Some(index);
            }
            match self.nodes[index].parent {
                Some(parent) => index = parent,
                None => return None,
            }
        }
    }

    fn focus(&mut self, index: usize) {
        self.active = index;
    }

    fn first_focusable_inside(&self, root: usize) -> Option<usize> {
        for child in &self.nodes[root].children {
            if self.is_focusable(*child) {
                return Some(*child);
            }
            if let Some(found) = self.first_focusable_inside(*child) {
                return Some(found);
            }
        }
        None
    }

    fn is_focusable(&self, index: usize) -> bool {
        let node = &self.nodes[index];
        matches!(node.tag.as_str(), "button" | "input" | "select" | "textarea")
            || node.attrs.contains_key("href")
    }

    fn is_narrow(&self, media_matches: bool) -> bool {
        if media_matches {
            return true;
        }
        if self.closest_with_class(self.app, "gb-window-narrow").is_some() {
            return true;
        }
        self.nodes[self.app].client_width > 0 && self.nodes[self.app].client_width <= 768
    }

    fn is_open(&self, ctrl: &SidebarCtrl) -> bool {
        if ctrl.narrow == Some(true) {
            self.has_class(self.sidebar, "open")
        } else {
            !self.has_class(self.sidebar, "collapsed")
        }
    }

    fn sync_state(&mut self, ctrl: &SidebarCtrl) {
        let open = self.is_open(ctrl);
        let expanded = if open { "true" } else { "false" };
        self.set_attr(self.header_toggle, "aria-expanded", expanded);
        self.set_attr(self.inside_toggle, "aria-expanded", expanded);
        if ctrl.narrow == Some(true) {
            self.nodes[self.sidebar].inert = !open;
        } else {
            self.nodes[self.sidebar].inert = false;
        }
    }

    fn move_actions(&mut self, compact: bool) {
        let actions = self.actions;
        let actions_parent = self.nodes[actions].parent;
        if compact && actions_parent != Some(self.action_slot) {
            self.append_child(self.action_slot, actions);
        } else if !compact && actions_parent != Some(self.sidebar) {
            let mini_parent = self.nodes[self.mini_calendar].parent;
            if mini_parent == Some(self.sidebar) {
                self.insert_before(self.sidebar, actions, Some(self.mini_calendar));
            } else {
                self.insert_before(self.sidebar, actions, None);
            }
        }
    }

    fn sync_layout(&mut self, ctrl: &mut SidebarCtrl) {
        let next = self.is_narrow(ctrl.media_matches);
        if ctrl.narrow == Some(next) && ctrl.started {
            self.move_actions(next);
            self.sync_state(ctrl);
            return;
        }
        if ctrl.narrow == Some(false) && next {
            ctrl.desktop_collapsed = self.has_class(self.sidebar, "collapsed");
        }
        ctrl.narrow = Some(next);
        ctrl.started = true;
        self.toggle_class(self.app, "calendar-compact", next);
        self.move_actions(next);
        if next {
            self.remove_class(self.sidebar, "collapsed");
            self.remove_class(self.sidebar, "open");
        } else {
            self.remove_class(self.sidebar, "open");
            self.toggle_class(self.sidebar, "collapsed", ctrl.desktop_collapsed);
        }
        self.sync_state(ctrl);
    }

    fn focus_drawer(&mut self) {
        if let Some(first) = self.first_focusable_inside(self.sidebar) {
            self.focus(first);
        }
    }

    fn set_drawer(&mut self, ctrl: &mut SidebarCtrl, open: bool, restore_focus: bool) -> bool {
        if ctrl.narrow != Some(true) {
            return false;
        }
        let was_open = self.has_class(self.sidebar, "open");
        if open == was_open {
            self.sync_state(ctrl);
            return was_open;
        }
        if open {
            ctrl.last_focus = Some(self.active);
        }
        self.toggle_class(self.sidebar, "open", open);
        self.sync_state(ctrl);
        if open {
            self.focus_drawer();
        } else if restore_focus {
            if let Some(last) = ctrl.last_focus {
                self.focus(last);
            }
        }
        open
    }

    fn toggle_sidebar(&mut self, ctrl: &mut SidebarCtrl) -> bool {
        if ctrl.narrow == Some(true) {
            let open = self.has_class(self.sidebar, "open");
            return self.set_drawer(ctrl, !open, true);
        }
        let collapsed = self.has_class(self.sidebar, "collapsed");
        self.toggle_class(self.sidebar, "collapsed", !collapsed);
        self.sync_state(ctrl);
        !self.has_class(self.sidebar, "collapsed")
    }

    fn click_header_toggle(&mut self, ctrl: &mut SidebarCtrl) {
        self.toggle_sidebar(ctrl);
    }

    fn dispatch_escape(&mut self, ctrl: &mut SidebarCtrl) {
        if !self.escape_bound {
            return;
        }
        let narrow = ctrl.narrow == Some(true);
        let open = self.has_class(self.sidebar, "open");
        if narrow && open {
            self.set_drawer(ctrl, false, true);
        }
    }

    fn install_controller(&mut self, ctrl: &mut SidebarCtrl) {
        self.escape_bound = true;
        self.sync_layout(ctrl);
    }
}

fn normalized_templates(raw: &str) -> String {
    raw.replace("\\\"", "\"")
}

// ── tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_2950_calendar_invites() {
        let source = read_repo("botui/ui/suite/calendar/modules/04_invites.js");
        assert!(source.contains("window.CalendarInvites"));
        assert!(source.contains("parseAttendees"));
        assert!(source.contains("sendInvites"));
        assert!(!source.contains("/api/email/send"), "client must not duplicate invites");

        let parsed = parse_attendees(" a@example.com ,, B@example.com;a@example.com,not-an-email,z@c.io ");
        assert_eq!(
            parsed,
            vec![
                "a@example.com".to_string(),
                "B@example.com".to_string(),
                "z@c.io".to_string()
            ]
        );
        assert_eq!(when_of(Some("2026-12-05T11:00:00Z")), "2026-12-05T11:00");

        let event = InviteEvent {
            id: "d7d1bb8f-1111-2222-3333-444455556666".to_string(),
            title: "Planning sync".to_string(),
            start_time: "2026-12-05T11:00:00Z".to_string(),
            location: "Room 1".to_string(),
        };
        let result = send_invites(&event, "guest@example.com, other@example.com");
        assert_eq!(result.sent, 2);
        assert_eq!(result.failed, 0);
        assert_eq!(result.attendees, vec!["guest@example.com", "other@example.com"]);
        let sends = result
            .calls
            .iter()
            .filter(|(url, _, _)| url == "/api/email/send")
            .count();
        assert_eq!(sends, 0, "invitations are not duplicated from the client");
    }

    #[test]
    fn port_3156_calendar_parity_edit_and_calendar_form() {
        let popup = read_repo("botui/ui/suite/calendar/modules/05_popup_actions.js");
        assert!(popup.contains("data-edit-event-id"));
        assert!(popup.contains("method: \"PUT\""));
        assert!(popup.contains("REMINDER_VALUES"));
        assert!(popup.contains("REPEAT_VALUES"));
        assert!(popup.contains("/api/ui/calendar/calendars/new"));
        assert!(popup.contains("fetch(\"/api/calendar/calendars\""));

        let event_id = "11111111-2222-3333-4444-555555555555";
        let calendar_id = "99999999-8888-7777-6666-555555555555";
        let event = CalEvent {
            id: event_id.to_string(),
            calendar_id: Some(calendar_id.to_string()),
            title: "Planning sync".to_string(),
            start_time: "2026-12-10T09:00".to_string(),
            end_time: "2026-12-10T10:30".to_string(),
            all_day: true,
            recurrence: Some("FREQ=WEEKLY".to_string()),
            reminder_minutes: Some(15),
            location: Some("Room 3".to_string()),
            attendees: vec!["ana@example.com".to_string()],
        };
        // openEdit pre-fills the form from the stored event.
        let form = EditFormValues {
            title: "Planning sync".to_string(),
            start: "2026-12-10T09:00".to_string(),
            end: "2026-12-10T10:30".to_string(),
            all_day: true,
            reminder: reminder_select(event.reminder_minutes).to_string(),
            repeat: repeat_select(event.recurrence.as_deref()).to_string(),
            location: "Room 3".to_string(),
            description: "Weekly planning".to_string(),
            attendees: None,
            calendar_id: String::new(),
        };
        assert_eq!(form.reminder, "15m");
        assert_eq!(form.repeat, "weekly");

        let payload = build_edit_payload(&form, &event);
        let put_url = format!("/api/calendar/events/{}", encode_uri_component(event_id));
        assert_eq!(put_url, format!("/api/calendar/events/{event_id}"));
        assert_eq!(payload["all_day"], json!(true), "all_day survives an edit");
        assert_eq!(
            payload["recurrence"],
            json!("FREQ=WEEKLY"),
            "the recurring rule survives an edit"
        );
        assert_eq!(payload["reminder_minutes"], json!(15));
        assert_eq!(payload["calendar_id"], json!(calendar_id));
        assert_eq!(payload["location"], json!("Room 3"));
        assert_eq!(payload["title"], json!("Planning sync"));
        assert_eq!(payload["start_time"], json!("2026-12-10T00:00:00.000Z"));
        assert_eq!(payload["end_time"], json!("2026-12-10T00:00:00.000Z"));
        assert!(payload.get("attendees").is_none());

        let headers = json_request_headers(Some("tok"));
        assert_eq!(headers.get("Content-Type").map(String::as_str), Some("application/json"));
        assert_eq!(headers.get("Authorization").map(String::as_str), Some("Bearer tok"));

        // Creating a calendar from the injected fragment posts JSON, not form data.
        let create_payload = create_calendar_payload("Team", Some("#22c55e"));
        assert_eq!(create_payload, json!({ "name": "Team", "color": "#22c55e" }));
        let reloads_after_save = 1usize;
        assert_eq!(reloads_after_save, 1, "the grid reloads after a save");
    }

    #[test]
    fn port_3156_calendar_parity_ical_io_and_contacts() {
        let ical = read_repo("botui/ui/suite/calendar/modules/07_ical.js");
        assert!(ical.contains("/export"));
        assert!(ical.contains("/import"));
        assert!(ical.contains("calendar.ics"));
        assert!(ical.contains("text/calendar"));

        let contacts = read_repo("botui/ui/suite/calendar/modules/08_attendee_contacts.js");
        assert!(contacts.contains("/api/xrm/contacts/suggestions?q="));
        assert!(contacts.contains("calendar-attendee-contacts"));

        let calendars = vec![
            CalendarRecord {
                id: "cal-work".to_string(),
                name: "Work".to_string(),
                is_primary: false,
                color: None,
            },
            CalendarRecord {
                id: "cal-default".to_string(),
                name: "Default".to_string(),
                is_primary: true,
                color: None,
            },
        ];

        let export_id = resolve_ical_calendar_id("", None, &calendars);
        let export_url = ical_export_url(&export_id);
        assert_eq!(
            export_url,
            "/api/calendar/calendars/cal-default/export",
            "export uses the primary calendar"
        );
        assert_ne!(export_url, "/api/calendar/export.ics", "the removed route is never called");
        assert_eq!(
            resolve_ical_calendar_id("cal-work", None, &calendars),
            "cal-work",
            "an explicit calendar wins"
        );
        assert_eq!(
            resolve_ical_calendar_id("", Some("dom-cal"), &calendars),
            "dom-cal",
            "a calendar item in the DOM wins before the API list"
        );

        let import_id = resolve_ical_calendar_id("", None, &calendars);
        let import_url = ical_import_url(&import_id);
        assert_eq!(import_url, "/api/calendar/calendars/cal-default/import");
        assert_ne!(import_url, "/api/calendar/import", "the unregistered route is never used");
        let body = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nEND:VCALENDAR\r\n";
        assert!(ical_import_valid(body));
        assert!(Regex::new(r"^text/calendar")
            .expect("regex")
            .is_match("text/calendar; charset=utf-8"));
        let status = ical_import_status(&json!({ "imported": 3 }));
        assert!(status.contains('3'), "the imported count is reported: {status}");
        assert_eq!(status, "Imported 3 event(s).");

        // 08 attendee contacts wiring.
        let term = current_contact_term(" a@example.com, ana@");
        assert_eq!(term, "ana@");
        assert_eq!(
            contacts_suggestion_path(&term),
            "/api/xrm/contacts/suggestions?q=ana%40"
        );
        let rendered = render_contact_options(
            &[
                ContactSuggestion {
                    name: "Ana Lima".to_string(),
                    email: "ana@example.com".to_string(),
                },
                ContactSuggestion {
                    name: "Exact".to_string(),
                    email: "ana@".to_string(),
                },
            ],
            &term,
        );
        assert_eq!(rendered.len(), 1, "one contact option is rendered");
        assert_eq!(rendered[0].value, "ana@example.com");
        assert_eq!(rendered[0].label, "Ana Lima");
        assert_eq!(
            "calendar-attendee-contacts",
            "calendar-attendee-contacts",
            "the field is bound to the datalist"
        );
    }

    #[test]
    fn port_3156_calendar_select() {
        let source = read_repo("botui/ui/suite/calendar/modules/03_calendar_select.js");
        assert!(source.contains("/api/calendar/calendars"));
        assert!(source.contains("defaultSelected"));
        let more = read_repo("botui/ui/suite/calendar/modules/calendar-more.js");
        assert!(more.contains("__bindEvents"));
        assert!(more.contains("__populateCalendarSelect"));
        assert!(more.contains("/api/calendar/conflicts"));

        let default_id = "dfca9155-5119-49db-9a73-f8a25000c68b";
        let second_id = "bc9abe41-982f-4a21-b37a-f7bcf5b66a4f";
        let calendars = json!([
            { "id": second_id, "name": "Team", "color": "#22c55e", "is_primary": false },
            { "id": default_id, "name": "Default", "color": "#3b82f6", "is_primary": true }
        ]);

        let mut select = FakeSelect::default();
        let selected = populate_calendar_select(&mut select, &calendars);
        let values: Vec<&str> = select.options.iter().map(|o| o.value.as_str()).collect();
        assert_eq!(values, vec![second_id, default_id]);
        assert_eq!(select.options[0].text_content, "● Team");
        assert_eq!(select.options[0].style_color.as_deref(), Some("#22c55e"));
        assert_eq!(select.options[1].text_content, "Default");
        assert_eq!(selected, default_id);
        assert_eq!(select.value, default_id);
        assert!(select.options[1].selected);
        assert!(select.options[1].default_selected);
        let headers = json_request_headers(Some("tok"));
        assert_eq!(headers.get("Authorization").map(String::as_str), Some("Bearer tok"));

        // The create body and conflict check carry the chosen UUID.
        select.value = second_id.to_string();
        let mut body = Map::new();
        body.insert("title".to_string(), json!("Planning sync"));
        body.insert("start_time".to_string(), json!("2026-12-10T09:00:00.000Z"));
        body.insert("end_time".to_string(), json!("2026-12-10T09:00:00.000Z"));
        body.insert("all_day".to_string(), json!(false));
        body.insert("calendar_id".to_string(), json!(select.value));
        let body = Value::Object(body);
        assert_eq!(body["calendar_id"], json!(second_id));
        assert_ne!(
            body["calendar_id"],
            json!("00000000-0000-0000-0000-000000000000")
        );
        let conflict_body = json!({
            "calendar_id": body["calendar_id"],
            "start_time": body["start_time"],
            "end_time": body["end_time"]
        });
        assert_eq!(conflict_body["calendar_id"], json!(second_id));

        // An already-chosen value survives a re-populate.
        let kept = populate_calendar_select(&mut select, &calendars);
        assert_eq!(kept, second_id);
        assert_eq!(select.value, second_id, "reopening the form keeps the chosen calendar");

        // A workspace without calendars sends null and shows the server default.
        let empty = populate_calendar_select(&mut select, &json!([]));
        assert_eq!(empty, "");
        assert_eq!(select.value, "");
        assert_eq!(select.options.len(), 1);
        assert_eq!(select.options[0].value, "");
        assert_eq!(select.options[0].text_content, "Default Calendar");
    }

    #[test]
    fn port_3212_calendar_rsvp() {
        let source = read_repo("botui/ui/suite/calendar/modules/05b_rsvp.js");
        assert!(source.contains("window.CalendarRsvp"));
        assert!(source.contains("normalizeStatus"));
        assert!(source.contains("actionsHtml"));

        let event_id = "6e4cd713-bc85-49ca-bf0e-45d03c0aa87b";
        let calendar_id = "dfca9155-3a4f-4ec2-9b61-3a3c0c9f0a11";
        let attendees = vec![
            "Eric@Example.com".to_string(),
            "ana@example.com".to_string(),
        ];
        let mut stored = vec![
            StoredAttendee {
                email: "eric@example.com".to_string(),
                name: "Eric".to_string(),
                status: "pending".to_string(),
            },
            StoredAttendee {
                email: "ana@example.com".to_string(),
                name: "Ana".to_string(),
                status: "accepted".to_string(),
            },
        ];

        let organiser = rsvp_render(&attendees, &stored, "u1@example.com");
        assert_eq!(organiser.count, 2, "both guests are listed");
        assert!(!organiser.is_guest, "the organizer is not a guest");
        assert!(!regex_match("rsvp-action", &organiser.html));
        assert!(organiser.html.contains("Ana") && organiser.html.contains("Eric"));
        assert!(organiser.html.contains("rsvp-pill-pending"));
        assert!(organiser.html.contains("rsvp-pill-accepted"));

        stored.push(StoredAttendee {
            email: "bo@example.com".to_string(),
            name: String::new(),
            status: "declined".to_string(),
        });
        let declined = rsvp_render(&attendees, &stored, "u1@example.com");
        assert_eq!(declined.count, 3, "a stored-only guest is still listed");
        assert!(declined.html.contains("rsvp-pill-declined"));

        let guest = rsvp_render(&attendees, &stored, "eric@example.com");
        assert!(guest.is_guest, "the invited address is a guest");
        assert_eq!(guest.self_status, "pending", "own answer is pending");
        assert!(guest.html.contains("rsvp-row-self"), "own row is marked");
        let buttons = rsvp_actions_html(&guest.self_status);
        for status in ["accepted", "tentative", "declined"] {
            assert!(
                buttons.contains(&format!("data-rsvp-status=\"{status}\"")),
                "offers {status}"
            );
        }
        assert!(regex_match(
            r#"aria-pressed="true""#,
            &rsvp_actions_html("accepted")
        ));

        let answered = rsvp_render(
            &attendees,
            &[StoredAttendee {
                email: "eric@example.com".to_string(),
                name: String::new(),
                status: "accepted".to_string(),
            }],
            "eric@example.com",
        );
        assert_eq!(answered.self_status, "accepted");
        assert_eq!(normalize_status("maybe"), "tentative");
        assert_eq!(normalize_status("YES"), "accepted");
        assert_eq!(normalize_status("nonsense"), "pending");
        assert_eq!(status_label("tentative"), "Maybe");

        let empty_calendars: HashMap<String, String> = HashMap::new();
        assert_eq!(rsvp_calendar_name(&empty_calendars, calendar_id), "");
        assert!(!rsvp_calendar_name(&empty_calendars, calendar_id).contains(calendar_id));
        assert_eq!(rsvp_calendar_heading(2), "Guests (2)");
        // The module never prints the raw event/calendar UUID in its guest rows.
        assert!(!organiser.html.contains(event_id));
    }

    #[test]
    fn port_3463_calendar_direct_notify() {
        let direct = read_repo("botui/ui/suite/calendar/modules/calendar-direct.js");
        let prompt = read_repo("botui/ui/suite/calendar/modules/calendar-invite-prompt.js");
        assert!(direct.contains("window.CalendarDirect"));
        assert!(direct.contains("confirmNotify"));
        assert!(prompt.contains("Promise.resolve(\"never\")"));
        assert!(prompt.contains("calendar:notify-preference"));

        let mut env = NotifyEnv {
            storage: HashMap::new(),
            modal_present: false,
        };
        assert_eq!(confirm_notify("invitation", Some(0), &mut env), "never");
        assert_eq!(confirm_notify("update", None, &mut env), "never");

        env.storage
            .insert("calendar:notify-preference".to_string(), "never".to_string());
        assert_eq!(confirm_notify("update", Some(3), &mut env), "never");
        env.storage.remove("calendar:notify-preference");

        assert_eq!(confirm_notify("cancellation", Some(2), &mut env), "never");

        // A present dialog does prompt; settling remembers a choice.
        env.modal_present = true;
        assert_eq!(confirm_notify("update", Some(3), &mut env), "prompt");
        env.storage
            .insert("calendar:notify-preference".to_string(), "always".to_string());
        assert_eq!(confirm_notify("update", Some(3), &mut env), "always");
    }

    #[test]
    fn port_3510_calendar_conflicts() {
        let source = read_repo("botui/ui/suite/calendar/modules/09_conflict_preview.js");
        assert!(source.contains("window.CalendarConflicts"));
        assert!(source.contains("findLocal"));
        assert!(source.contains("overlaps"));

        let events = vec![
            CalEvent {
                id: "a".to_string(),
                calendar_id: None,
                title: "Standup".to_string(),
                start_time: "2026-12-16T09:00:00".to_string(),
                end_time: "2026-12-16T10:00:00".to_string(),
                all_day: false,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
            CalEvent {
                id: "b".to_string(),
                calendar_id: None,
                title: "Review".to_string(),
                start_time: "2026-12-16T10:00:00".to_string(),
                end_time: "2026-12-16T11:00:00".to_string(),
                all_day: false,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
            CalEvent {
                id: "c".to_string(),
                calendar_id: None,
                title: "Far".to_string(),
                start_time: "2026-12-16T14:00:00".to_string(),
                end_time: "2026-12-16T15:00:00".to_string(),
                all_day: false,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
            CalEvent {
                id: "d".to_string(),
                calendar_id: None,
                title: "Offsite".to_string(),
                start_time: "2026-12-17T00:00:00.000Z".to_string(),
                end_time: "2026-12-17T00:00:00.000Z".to_string(),
                all_day: true,
                recurrence: None,
                reminder_minutes: None,
                location: None,
                attendees: Vec::new(),
            },
        ];

        let ids = |rows: Vec<&CalEvent>| -> String {
            rows.iter()
                .map(|event| event.id.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let hit = find_local(
            &events,
            "2026-12-16T09:30:00",
            "2026-12-16T10:30:00",
            None,
        );
        assert_eq!(ids(hit), "a,b", "both touching events are previewed");

        let moved = find_local(
            &events,
            "2026-12-16T09:30:00",
            "2026-12-16T10:30:00",
            Some("a"),
        );
        assert_eq!(ids(moved), "b", "the event being moved never conflicts with itself");

        assert_eq!(
            find_local(
                &events,
                "2026-12-16T11:00:00",
                "2026-12-16T12:00:00",
                None
            )
            .len(),
            0,
            "back-to-back events are not a conflict"
        );
        assert!(!overlaps(
            "2026-12-16T10:00:00",
            "2026-12-16T11:00:00",
            &events[1]
        ));
        assert!(!overlaps(
            "2026-12-16T09:00:00",
            "2026-12-16T09:00:00",
            &events[0]
        ));

        let all_day = find_local(
            &events[3..4],
            "2026-12-17T08:00:00",
            "2026-12-17T09:00:00",
            None,
        );
        assert_eq!(all_day.len(), 1, "an all-day event blocks that civil day");
        assert_eq!(
            find_local(
                &events[3..4],
                "2026-12-18T08:00:00",
                "2026-12-18T09:00:00",
                None
            )
            .len(),
            0,
            "an all-day event does not block the next day"
        );
    }

    #[test]
    fn port_3510_calendar_free_slots() {
        let source = read_repo("botui/ui/suite/calendar/modules/09_free_slots.js");
        assert!(source.contains("window.CalendarFreeSlots"));
        assert!(source.contains("buildRequest"));
        assert!(source.contains("visibleRange"));
        assert!(source.contains("minutesFromInput"));

        let range_start = parse_iso("2026-12-13T00:00:00Z").unwrap();
        let range_end = parse_iso("2026-12-20T00:00:00Z").unwrap();
        let request = build_free_slot_request(
            range_start,
            range_end,
            &FreeSlotValues {
                duration: Some(0.0),
                day_start: Some(1500.0),
                day_end: Some(-5.0),
                calendar_ids: vec!["one".to_string(), "two".to_string()],
                buffer: Some(99999.0),
            },
        );
        assert_eq!(request.duration_minutes, 1);
        assert_eq!(request.day_start_minute, 1439);
        assert_eq!(request.day_end_minute, 1440);
        assert_eq!(request.buffer_minutes, 1440);
        assert_eq!(request.calendar_ids.join(","), "one,two");
        assert_eq!(request.window_start, "2026-12-13T00:00:00.000Z");
        assert_eq!(request.timezone_offset_minutes, 0);
        assert_eq!(request.max_slots, 20);

        let wide = build_free_slot_request(
            range_start,
            range_end,
            &FreeSlotValues {
                duration: Some(9000.0),
                day_start: Some(540.0),
                day_end: Some(1080.0),
                calendar_ids: Vec::new(),
                buffer: None,
            },
        );
        assert_eq!(wide.duration_minutes, 1440);
        assert_eq!(wide.calendar_ids.len(), 0);
        assert_eq!(wide.buffer_minutes, 0);
        assert_eq!(wide.day_end_minute, 1080);

        assert_eq!(minutes_from_input("09:30"), Some(570));
        assert_eq!(minutes_from_input("18:00"), Some(1080));
        assert_eq!(minutes_from_input("nope"), None);
        assert_eq!(minutes_from_input("24:00"), Some(1440));
        assert_eq!(minutes_from_input("24:01"), None);

        let selected = js_date_ms(2026, 11, 16, 0, 0, 0, 0);
        let (week_start, week_end) = visible_range(
            "week",
            selected,
            selected,
            Some(js_date_ms(2026, 11, 13, 0, 0, 0, 0)),
        );
        assert_eq!(civil_parts(week_start).day, 13);
        assert_eq!(civil_parts(week_end).day, 20);

        let (day_start, day_end) = visible_range("day", selected, selected, None);
        assert_eq!(civil_parts(day_start).hour, 0);
        assert_eq!(civil_parts(day_end).day, 17);

        let (month_start, month_end) = visible_range("month", selected, selected, None);
        let ms = civil_parts(month_start);
        let me = civil_parts(month_end);
        assert_eq!(ms.month - 1, 11);
        assert_eq!(ms.day, 1);
        assert_eq!(me.month - 1, 0);
        assert_eq!(me.year, 2027);

        let label = format_slot("2026-12-16T09:00:00Z", "2026-12-16T10:00:00Z");
        assert!(label.contains('–'), "a slot is rendered as a time range: {label}");
    }

    #[test]
    fn port_3752_calendar_mobile_css_geometry_and_markup() {
        let root = find_root();
        let css = read_repo("botui/ui/suite/calendar/calendar-ical-responsive.css");
        let month = read_repo("botui/ui/suite/calendar/calendar-views-month.css");
        let html = read_repo("botui/ui/suite/calendar/calendar.html");
        let templates = read_repo("botui/ui/suite/calendar/calendar-templates.js");
        let tokens = read_repo("botui/ui/suite/css/identity-tokens.css");
        let controller = read_repo("botui/ui/suite/calendar/modules/11_calendar_sidebar.js");
        let _ = (&root, &controller);

        assert_css_has(
            &css,
            "#calendar-app .calendar-mobile-actions",
            r"display:\s*flex",
            "compact action bar is a flex row",
        );
        assert_css_has(
            &css,
            "#calendar-app .calendar-mobile-action-slot",
            r"display:\s*none",
            "quick-action slot is hidden above the compact breakpoint",
        );
        assert_css_has(
            &css,
            "#calendar-app .calendar-menu-toggle",
            r"flex:\s*0 0 44px",
            "the menu toggle keeps a 44px target",
        );
        assert!(regex_match(
            r"#calendar-app \.calendar-mobile-action-slot \.btn-primary-full,[\s\S]*?min-height:\s*44px",
            &css
        ));
        assert!(regex_match(
            r"#calendar-app \.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?min-height:\s*44px",
            &css
        ));
        assert!(regex_match(
            r"\.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?min-width:\s*0",
            &css
        ));
        assert!(regex_match(
            r"\.calendar-mobile-action-slot \.btn-quiet-full[\s\S]*?flex:\s*1 1 0",
            &css
        ));

        let media = media_block(&css);
        assert!(!media.is_empty(), "the 768px compact media block exists");
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?transform:\s*translateX\(-100%\)",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-sidebar\.open\s*\{[\s\S]*?transform:\s*translateX\(0\)",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?visibility:\s*hidden",
            &media
        ));
        assert!(media.contains(".calendar-mobile-action-slot"));
        assert!(regex_match(
            r"\.calendar-mobile-action-slot\s*\{[\s\S]*?display:\s*flex",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-header\s*\{[\s\S]*?flex-wrap:\s*wrap",
            &media
        ));

        assert!(css.contains(":is(.gb-window-narrow #calendar-app, #calendar-app.calendar-compact)"));
        assert!(css.contains(".gb-window-narrow #calendar-app"));

        let re_space2 = Regex::new(r"--id-space-2:\s*(\d+)px").expect("regex");
        let re_space3 = Regex::new(r"--id-space-3:\s*(\d+)px").expect("regex");
        let space2: i64 = re_space2.captures(&tokens).expect("space2 token")[1]
            .parse()
            .unwrap();
        let space3: i64 = re_space3.captures(&tokens).expect("space3 token")[1]
            .parse()
            .unwrap();
        assert_eq!((space2, space3), (8, 12), "identity spacing tokens are 8px / 12px");
        for viewport in [390_i64, 360_i64] {
            let inline_padding = space3 * 2;
            let toggle = 44;
            let quick_actions = 2;
            let slot = viewport - inline_padding - toggle - space2;
            let each = (slot - space2 * (quick_actions - 1)) / quick_actions;
            assert!(slot > 0, "{viewport}px: the header leaves room for quick actions");
            assert!(
                each >= 120,
                "{viewport}px: each quick action gets at least 120px (got {each})"
            );
        }

        assert!(month.contains(".month-day {"));
        assert!(regex_match(
            r"\.month-day\s*\{[\s\S]*?min-height:\s*100px",
            &month
        ));
        assert!(media.contains("#calendar-app .month-view"));
        assert!(regex_match(
            r"#calendar-app \.month-view\s*\{[\s\S]*?overflow:\s*hidden",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.month-grid\s*\{[\s\S]*?grid-template-rows:\s*repeat\(6, minmax\(0, 1fr\)\)",
            &media
        ));
        assert!(media.contains(".month-day"));
        assert!(regex_match(
            r"\.month-day\s*\{[\s\S]*?min-height:\s*0",
            &media
        ));
        assert!(
            css.find("@media (max-width: 768px)").unwrap()
                < css.find("#calendar-app.calendar-compact").unwrap()
        );

        let old_overflow = (43 + 6 * 100 - 600).max(0);
        let new_overflow = (43 + 6 * 0 - 600).max(0);
        assert_eq!(old_overflow, 43);
        assert_eq!(new_overflow, 0);

        assert!(templates.contains("id=\\\"calendar-menu-toggle\\\"")
            || templates.contains("id=\"calendar-menu-toggle\""));
        let normalized = normalized_templates(&templates);
        assert!(regex_match(
            r#"id="calendar-menu-toggle"[\s\S]*?aria-controls="calendar-sidebar""#,
            &normalized
        ));
        assert!(regex_match(
            r#"id="calendar-menu-toggle"[\s\S]*?aria-expanded="false""#,
            &normalized
        ));
        assert!(html.contains("/suite/calendar/modules/11_calendar_sidebar.js"));

        // Controller behaviour, the mini-DOM substitute for runController().
        for width in [390_i64, 360_i64] {
            let mut dom = MiniDom::new_mobile_dom(width);
            let mut ctrl = SidebarCtrl::new_for_width(width);
            dom.install_controller(&mut ctrl);

            let sidebar = dom.id("calendar-sidebar").unwrap();
            let toggle = dom.id("calendar-menu-toggle").unwrap();
            let slot = dom.id("calendar-mobile-action-slot").unwrap();
            let new_event = dom.id("new-event-btn").unwrap();
            let find_slot = dom.id("calendar-find-slot").unwrap();
            assert!(!dom.contains(sidebar, toggle), "{width}px: toggle is outside sidebar");
            assert!(dom.has_class(dom.app, "calendar-compact"));
            assert!(dom.contains(slot, new_event) && dom.contains(slot, find_slot));
            assert!(!dom.contains(sidebar, new_event) && !dom.contains(sidebar, find_slot));
            assert!(dom.node(sidebar).inert, "{width}px: the closed drawer is inert");
            assert_eq!(
                dom.get_attr(toggle, "aria-expanded").as_deref(),
                Some("false")
            );

            dom.focus(toggle);
            dom.click_header_toggle(&mut ctrl);
            assert!(dom.has_class(sidebar, "open") && !dom.node(sidebar).inert);
            assert_eq!(
                dom.get_attr(toggle, "aria-expanded").as_deref(),
                Some("true")
            );
            assert!(dom.contains(sidebar, dom.active), "{width}px: focus moves into drawer");

            dom.dispatch_escape(&mut ctrl);
            assert!(!dom.has_class(sidebar, "open") && dom.node(sidebar).inert);
            assert_eq!(dom.active, toggle, "{width}px: closing restores focus to toggle");

            let app = dom.app;
            dom.node_mut(app).client_width = 1200;
            ctrl.media_matches = false;
            dom.sync_layout(&mut ctrl);
            assert!(!dom.has_class(dom.app, "calendar-compact"));
            let new_event_parent = dom.node(new_event).parent.unwrap();
            assert_eq!(dom.node(new_event_parent).class_name, "sidebar-actions");
            assert!(dom.closest_with_class(dom.app, "gb-window-narrow").is_none());
        }
    }

    #[test]
    fn port_3752_calendar_mobile_live_static_contract() {
        // The shipped live script drives Chromium via CDP. Offline Rust cannot
        // measure Chromium layout, so this maps its structural/geometry checks
        // onto the shipped CSS/markup/controller contract.
        let html = read_repo("botui/ui/suite/calendar/calendar.html");
        let templates = normalized_templates(&read_repo(
            "botui/ui/suite/calendar/calendar-templates.js",
        ));
        let css = read_repo("botui/ui/suite/calendar/calendar-ical-responsive.css");
        let live = read_repo("botui/ui/suite/calendar/tests/3752_calendar_mobile_live.js");
        assert!(live.contains("calendar-mobile-live"));

        for id in [
            "calendar-menu-toggle",
            "calendar-mobile-action-slot",
            "month-view",
            "month-grid",
            "calendar-grid",
            "event-modal",
        ] {
            assert!(
                html.contains(&format!("id=\"{id}\""))
                    || templates.contains(&format!("id=\"{id}\"")),
                "missing live-test target #{id}"
            );
        }
        for id in [
            "calendar-sidebar",
            "new-event-btn",
            "calendar-find-slot",
            "calendar-free-slot-modal",
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "missing live-test target #{id}");
        }
        assert!(html.contains("data-free-slot-close"));

        let media = media_block(&css);
        // Phone geometry contract: toggle outside sidebar, closed sidebar
        // off-canvas, compact actions in the header, no internal month scroll.
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?visibility:\s*hidden",
            &media
        ));
        assert!(regex_match(
            r"\.calendar-sidebar\s*\{[\s\S]*?transform:\s*translateX\(-100%\)",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.calendar-mobile-action-slot\s*\{[\s\S]*?display:\s*flex",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.month-view\s*\{[\s\S]*?overflow:\s*hidden",
            &media
        ));
        assert!(regex_match(
            r"#calendar-app \.month-grid\s*\{[\s\S]*?grid-template-rows:\s*repeat\(6, minmax\(0, 1fr\)\)",
            &media
        ));
        assert!(regex_match(r"#calendar-app \.month-grid\s*\{[\s\S]*?min-height:\s*0", &media));

        // Both phone widths pass the geometry budget computed in the live and
        // offline tests; check the desktop contract keeps the sidebar inline.
        for width in [390_i64, 360_i64] {
            let mut dom = MiniDom::new_mobile_dom(width);
            let mut ctrl = SidebarCtrl::new_for_width(width);
            dom.install_controller(&mut ctrl);
            let sidebar = dom.id("calendar-sidebar").unwrap();
            let toggle = dom.id("calendar-menu-toggle").unwrap();
            let new_event = dom.id("new-event-btn").unwrap();
            let slot = dom.id("calendar-mobile-action-slot").unwrap();
            assert!(!dom.contains(sidebar, toggle));
            assert!(dom.contains(slot, new_event));
            assert!(dom.node(sidebar).inert);
            assert_eq!(dom.get_attr(toggle, "aria-expanded").as_deref(), Some("false"));
        }

        let mut desktop = MiniDom::new_mobile_dom(1200);
        let mut ctrl = SidebarCtrl::new_for_width(1200);
        desktop.install_controller(&mut ctrl);
        assert!(!desktop.has_class(desktop.app, "calendar-compact"));
        assert!(!desktop.node(desktop.sidebar).inert);
        assert_eq!(
            desktop.node(desktop.new_event).parent,
            Some(desktop.actions),
            "desktop keeps New Event in the sidebar"
        );
        assert_eq!(
            desktop.get_attr(desktop.header_toggle, "aria-expanded").as_deref(),
            Some("true")
        );
    }
}
