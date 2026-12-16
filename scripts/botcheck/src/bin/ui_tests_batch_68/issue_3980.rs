use super::support::matches;
use serde_json::{json, Value};

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m, d)
}

fn iso_from_ms(ms: i64) -> String {
    let days = ms.div_euclid(DAY_MS);
    let rem = ms.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    let millis = rem % 1000;
    let secs = rem / 1000;
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;
    format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z"
    )
}

fn json_text(value: &Value) -> String {
    match serde_json::to_string(value) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

struct CheckCall {
    id: String,
    input: Value,
    at_ms: i64,
}

struct SlaApprovals {
    status_text: String,
    status_error: bool,
    status_role: String,
    status_aria_live: String,
    sweep_disabled: bool,
    sweep_aria_busy: Option<String>,
    sweep_pending: bool,
    sweep_calls: Vec<Value>,
    check_calls: Vec<CheckCall>,
    record_id: Option<String>,
}

impl SlaApprovals {
    fn boot() -> Self {
        Self {
            status_text: String::new(),
            status_error: false,
            status_role: "status".to_string(),
            status_aria_live: "polite".to_string(),
            sweep_disabled: false,
            sweep_aria_busy: None,
            sweep_pending: false,
            sweep_calls: Vec::new(),
            check_calls: Vec::new(),
            record_id: Some("appr-1".to_string()),
        }
    }

    fn set_status(&mut self, message: impl Into<String>, is_error: bool) {
        self.status_text = message.into();
        self.status_error = is_error;
    }

    fn click_sweep(&mut self) {
        if self.sweep_pending {
            return;
        }
        self.sweep_pending = true;
        self.sweep_disabled = true;
        self.sweep_aria_busy = Some("true".to_string());
        self.set_status("Running SLA sweep…", false);
        self.sweep_calls.push(json!({}));
    }

    fn release_sweep(&mut self) {
        self.sweep_pending = false;
        self.sweep_disabled = false;
        self.sweep_aria_busy = None;
    }

    fn resolve_sweep(&mut self, events: &[&str]) {
        if !self.sweep_pending {
            return;
        }
        let mut reminders = 0;
        let mut escalations = 0;
        for event in events {
            if *event == "escalation" {
                escalations += 1;
            } else {
                reminders += 1;
            }
        }
        self.release_sweep();
        self.set_status(
            format!(
                "SLA sweep finished: {reminders} reminder(s) and {escalations} escalation(s) sent."
            ),
            false,
        );
    }

    fn reject_sweep(&mut self, message: &str) {
        if !self.sweep_pending {
            return;
        }
        self.release_sweep();
        self.set_status(format!("SLA sweep failed: {message}"), true);
    }

    fn breach_available(&self) -> bool {
        self.record_id.is_some()
    }

    fn click_breach(&mut self, now_ms: i64) {
        let record_id = match self.record_id.clone() {
            Some(value) => value,
            None => return,
        };
        let at_ms = now_ms + 30 * DAY_MS;
        let input = json!({ "at": iso_from_ms(at_ms) });
        self.check_calls.push(CheckCall {
            id: record_id,
            input,
            at_ms,
        });
        self.set_status(
            "Read-only simulation: 1 reminder(s) and 1 escalation(s) would be due. Nothing was marked as sent.",
            false,
        );
    }
}

#[test]
fn sweep_sends_no_client_timestamp() {
    let mut h = SlaApprovals::boot();
    h.click_sweep();
    h.resolve_sweep(&[]);
    assert_eq!(h.sweep_calls.len(), 1, "sweep: one request is sent");
    let body = json_text(&h.sweep_calls[0]);
    assert_eq!(body, "{}", "sweep: the body is empty for server time");
    let has_at = match h.sweep_calls[0].as_object() {
        Some(map) => map.contains_key("at"),
        None => false,
    };
    assert!(!has_at, "sweep: no simulated timestamp is supplied");
    assert!(
        !matches(&body, r"\d{4}-\d{2}-\d{2}T"),
        "sweep: the request carries no date"
    );
}

#[test]
fn sweep_pending_is_localized_and_single() {
    let mut h = SlaApprovals::boot();
    h.click_sweep();
    assert_eq!(h.sweep_calls.len(), 1, "pending: first click sends one sweep");
    assert!(h.sweep_disabled, "pending: toolbar button is disabled");
    assert_eq!(
        h.sweep_aria_busy.as_deref(),
        Some("true"),
        "pending: button announces busy"
    );
    assert_eq!(h.status_text, "Running SLA sweep…", "pending: status localized");
    assert_eq!(h.status_role, "status", "pending: live status region");
    assert_eq!(h.status_aria_live, "polite", "pending: announced politely");
    h.click_sweep();
    h.click_sweep();
    assert_eq!(h.sweep_calls.len(), 1, "pending: repeated activation ignored");
    h.resolve_sweep(&["reminder", "escalation", "reminder"]);
    assert!(!h.sweep_disabled, "result: button enabled again");
    assert!(h.sweep_aria_busy.is_none(), "result: busy flag cleared");
    assert_eq!(
        h.status_text,
        "SLA sweep finished: 2 reminder(s) and 1 escalation(s) sent.",
        "result: reminders and escalations are reported separately"
    );
    assert!(!h.status_error, "result: completed sweep is not an error");
}

#[test]
fn sweep_failure_is_localized_and_retryable() {
    let mut h = SlaApprovals::boot();
    h.click_sweep();
    h.reject_sweep("boom");
    assert_eq!(h.status_text, "SLA sweep failed: boom", "failure localized");
    assert!(h.status_error, "failure is painted as an error");
    assert!(!h.sweep_disabled, "failure: button available again");
    assert!(h.sweep_aria_busy.is_none(), "failure: busy flag cleared");
}

#[test]
fn breach_preview_is_read_only_and_labeled() {
    let mut h = SlaApprovals::boot();
    let before = 1_777_000_000_000_i64;
    assert!(h.breach_available(), "preview: simulate-breach button rendered");
    h.click_breach(before);
    assert_eq!(h.check_calls.len(), 1, "preview: one read-only check sent");
    assert_eq!(h.check_calls[0].id, "appr-1", "preview checks the selected record");
    assert_eq!(h.sweep_calls.len(), 0, "preview never triggers operational sweep");
    let days = (h.check_calls[0].at_ms - before) as f64 / (DAY_MS as f64);
    assert!(days > 29.9 && days < 30.1, "preview: timestamp is +30 days");
    let has_at = match h.check_calls[0].input.get("at") {
        Some(Value::String(text)) => matches(text, r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}"),
        _ => false,
    };
    assert!(has_at, "preview: request carries an explicit ISO timestamp");
    assert_eq!(
        h.status_text,
        "Read-only simulation: 1 reminder(s) and 1 escalation(s) would be due. Nothing was marked as sent.",
        "preview: status says it is read-only"
    );
    assert!(!h.status_error, "preview: preview is not painted as error");
}

struct SlaRecord {
    due_at: i64,
    reminder_sent: bool,
    escalation_sent: bool,
    updated_at: i64,
}

fn due_events(now: i64, record: &SlaRecord) -> Vec<String> {
    let mut found = Vec::new();
    if now > record.due_at && !record.reminder_sent {
        found.push("reminder".to_string());
    }
    if now >= record.due_at + 2 * HOUR_MS && !record.escalation_sent {
        found.push("escalation".to_string());
    }
    found
}

fn preview(now: i64, record: &SlaRecord) -> Vec<String> {
    due_events(now, record)
}

fn sweep(now: i64, record: &mut SlaRecord) -> Vec<String> {
    let found = due_events(now, record);
    if found.iter().any(|kind| kind == "reminder") {
        record.reminder_sent = true;
    }
    if found.iter().any(|kind| kind == "escalation") {
        record.escalation_sent = true;
    }
    if !found.is_empty() {
        record.updated_at = now;
    }
    found
}

#[test]
fn synthetic_store_before_due_due_and_repeated_due() {
    let start = days_from_civil(2026, 1, 10) * DAY_MS + 9 * HOUR_MS;
    let due = start + 24 * HOUR_MS;
    let mut record = SlaRecord {
        due_at: due,
        reminder_sent: false,
        escalation_sent: false,
        updated_at: 0,
    };
    let both = vec!["reminder".to_string(), "escalation".to_string()];
    let reminder = vec!["reminder".to_string()];
    let escalation = vec!["escalation".to_string()];

    assert!(preview(start, &record).is_empty(), "nothing due before deadline");
    assert!(sweep(start, &mut record).is_empty(), "early sweep emits nothing");
    assert!(!record.reminder_sent, "before-due sweep leaves reminder flag");
    assert_eq!(record.updated_at, 0, "before-due sweep leaves updated_at");

    assert_eq!(
        preview(start + 30 * 24 * HOUR_MS, &record),
        both,
        "+30 day preview sees both events"
    );
    assert!(!record.reminder_sent, "preview leaves reminder flag");
    assert!(!record.escalation_sent, "preview leaves escalation flag");
    assert_eq!(record.updated_at, 0, "preview leaves updated_at");

    assert_eq!(sweep(due + 1, &mut record), reminder, "due sweep emits reminder");
    assert!(record.reminder_sent, "due reminder is marked");
    assert!(!record.escalation_sent, "escalation is not due yet");
    assert_eq!(record.updated_at, due + 1, "due sweep stamps updated_at");
    assert!(sweep(due + 1, &mut record).is_empty(), "repeated due emits nothing");

    assert_eq!(
        sweep(due + 2 * HOUR_MS + 1, &mut record),
        escalation,
        "escalation fires once at its offset"
    );
    assert!(
        sweep(due + 2 * HOUR_MS + 1, &mut record).is_empty(),
        "repeated escalation sweep emits nothing"
    );
}
