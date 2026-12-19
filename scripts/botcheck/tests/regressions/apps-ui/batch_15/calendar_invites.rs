use super::*;

// ── #2950 invites (04_invites.js) ──────────────────────────────────────────

pub(crate) fn invite_email_re() -> Regex {
    match Regex::new(r"^[^\s@,;<>]+@[^\s@,;<>]+\.[^\s@,;<>]+$") {
        Ok(valid) => valid,
        Err(error) => {
            assert!(false, "valid email regex: {error}");
            Regex::new("a^").unwrap_or_else(|_| loop {})
        }
    }
}

pub(crate) fn parse_attendees(raw: &str) -> Vec<String> {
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

pub(crate) fn when_of(start_time: Option<&str>) -> String {
    let value = start_time.unwrap_or("");
    value.chars().take(16).collect()
}

#[derive(Clone)]
pub(crate) struct InviteEvent {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) start_time: String,
    pub(crate) location: String,
}

#[derive(Clone, Debug)]
pub(crate) struct InviteResult {
    pub(crate) sent: usize,
    pub(crate) failed: usize,
    pub(crate) attendees: Vec<String>,
    pub(crate) calls: Vec<(String, String, Map<String, Value>)>,
}

pub(crate) fn send_invites(event: &InviteEvent, raw_attendees: &str) -> InviteResult {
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
pub(crate) struct CalEvent {
    pub(crate) id: String,
    pub(crate) calendar_id: Option<String>,
    pub(crate) title: String,
    pub(crate) start_time: String,
    pub(crate) end_time: String,
    pub(crate) all_day: bool,
    pub(crate) recurrence: Option<String>,
    pub(crate) reminder_minutes: Option<i64>,
    pub(crate) location: Option<String>,
    pub(crate) attendees: Vec<String>,
}

#[derive(Clone, Debug)]
pub(crate) struct EditFormValues {
    pub(crate) title: String,
    pub(crate) start: String,
    pub(crate) end: String,
    pub(crate) all_day: bool,
    pub(crate) reminder: String,
    pub(crate) repeat: String,
    pub(crate) location: String,
    pub(crate) description: String,
    pub(crate) attendees: Option<String>,
    pub(crate) calendar_id: String,
}

pub(crate) fn reminder_value(select: &str) -> Option<i64> {
    match select {
        "5m" => Some(5),
        "15m" => Some(15),
        "1h" => Some(60),
        "1d" => Some(1440),
        _ => None,
    }
}

pub(crate) fn repeat_value(select: &str) -> Option<&'static str> {
    match select {
        "daily" => Some("FREQ=DAILY"),
        "weekly" => Some("FREQ=WEEKLY"),
        "monthly" => Some("FREQ=MONTHLY"),
        _ => None,
    }
}

pub(crate) fn reminder_select(minutes: Option<i64>) -> &'static str {
    match minutes {
        Some(5) => "5m",
        Some(15) => "15m",
        Some(60) => "1h",
        Some(1440) => "1d",
        _ => "",
    }
}

pub(crate) fn repeat_select(rule: Option<&str>) -> &'static str {
    match rule {
        Some("FREQ=DAILY") => "daily",
        Some("FREQ=WEEKLY") => "weekly",
        Some("FREQ=MONTHLY") => "monthly",
        _ => "",
    }
}

pub(crate) fn all_day_instant(value: &str) -> String {
    let day: String = value.chars().take(10).collect();
    let Ok(date_re) = Regex::new(r"^\d{4}-\d{2}-\d{2}$") else {
        assert!(false, "regex");
        return String::new();
    };
    if date_re.is_match(&day) {
        format!("{day}T00:00:00.000Z")
    } else {
        String::new()
    }
}

pub(crate) fn json_form_date(value: &str, all_day: bool) -> String {
    if all_day {
        all_day_instant(value)
    } else {
        parse_iso(value)
            .map(to_iso)
            .unwrap_or_else(|| "Invalid Date".to_string())
    }
}

pub(crate) fn build_edit_payload(form: &EditFormValues, event: &CalEvent) -> Value {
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

pub(crate) fn json_request_headers(token: Option<&str>) -> HashMap<String, String> {
    let mut headers = HashMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    if let Some(token) = token {
        if !token.is_empty() {
            headers.insert("Authorization".to_string(), format!("Bearer {token}"));
        }
    }
    headers
}

pub(crate) fn create_calendar_payload(name: &str, color: Option<&str>) -> Value {
    let mut payload = Map::new();
    payload.insert("name".to_string(), json!(name.trim()));
    if let Some(color) = color {
        payload.insert("color".to_string(), json!(color));
    }
    Value::Object(payload)
}

#[derive(Clone, Debug)]
pub(crate) struct CalendarRecord {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) is_primary: bool,
    pub(crate) color: Option<String>,
}

pub(crate) fn primary_calendar(list: &[CalendarRecord]) -> Option<&CalendarRecord> {
    list.iter()
        .find(|calendar| calendar.is_primary)
        .or_else(|| list.first())
}

pub(crate) fn resolve_ical_calendar_id(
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

pub(crate) fn ical_export_url(calendar_id: &str) -> String {
    format!(
        "/api/calendar/calendars/{}/export",
        encode_uri_component(calendar_id)
    )
}

pub(crate) fn ical_import_url(calendar_id: &str) -> String {
    format!(
        "/api/calendar/calendars/{}/import",
        encode_uri_component(calendar_id)
    )
}

pub(crate) fn ical_import_valid(text: &str) -> bool {
    match Regex::new(r"(?i)BEGIN:VCALENDAR") {
        Ok(regex) => regex.is_match(text),
        Err(error) => {
            assert!(false, "regex: {error}");
            false
        }
    }
}

pub(crate) fn ical_import_status(result: &Value) -> String {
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
pub(crate) struct ContactSuggestion {
    pub(crate) name: String,
    pub(crate) email: String,
}

#[derive(Clone, Debug)]
pub(crate) struct RenderedOption {
    pub(crate) value: String,
    pub(crate) label: String,
}

pub(crate) fn current_contact_term(value: &str) -> String {
    value
        .split(|ch| ch == ',' || ch == ';' || ch == '\n')
        .last()
        .unwrap_or("")
        .trim()
        .to_string()
}

pub(crate) fn render_contact_options(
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

pub(crate) fn contacts_suggestion_path(term: &str) -> String {
    format!(
        "/api/xrm/contacts/suggestions?q={}",
        encode_uri_component(term)
    )
}
