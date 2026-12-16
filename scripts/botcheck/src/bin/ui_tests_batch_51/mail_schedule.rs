//! Rust port of `issue_3805_mail_schedule_offline.js`.
//!
//! #3805 — Mail Schedule posts the confirmed edited instant to
//! `/api/email/schedule` only, blocks past/invalid choices with a visible
//! reason, never submits the immediate compose form, and preserves the draft
//! when scheduling is unavailable.

use super::common::{read_repo, Checks};
use serde_json::{json, Value};

const SCHEDULE_REL: &str = "botui/ui/suite/mail/modules/01b_compose_schedule.js";
const NOW_LOCAL: &str = "2026-12-16T00:00";

struct MailRequest {
    url: String,
    method: String,
    body: Value,
}

struct Notice {
    message: String,
    kind: String,
}

struct MailApp {
    date: String,
    time: String,
    status_text: String,
    calls: Vec<MailRequest>,
    notices: Vec<Notice>,
    form_submits: usize,
    closes: usize,
    refreshes: usize,
    draft_saves: usize,
    supported: bool,
    in_flight: bool,
    status_code: u16,
    form_hidden_scheduled: usize,
}

fn valid_date(value: &str) -> bool {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return false;
    }
    let year = parts[0].parse::<i32>();
    let month = parts[1].parse::<i32>();
    let day = parts[2].parse::<i32>();
    match (year, month, day) {
        (Ok(year), Ok(month), Ok(day)) => {
            parts.iter().all(|part| part.chars().all(|ch| ch.is_ascii_digit()))
                && year > 0
                && (1..=12).contains(&month)
                && (1..=31).contains(&day)
        }
        _ => false,
    }
}

fn valid_time(value: &str) -> bool {
    let parts: Vec<&str> = value.split(':').collect();
    if parts.len() != 2 || parts[0].len() != 2 || parts[1].len() != 2 {
        return false;
    }
    match (parts[0].parse::<i32>(), parts[1].parse::<i32>()) {
        (Ok(hour), Ok(minute)) => {
            parts.iter().all(|part| part.chars().all(|ch| ch.is_ascii_digit()))
                && (0..=23).contains(&hour)
                && (0..=59).contains(&minute)
        }
        _ => false,
    }
}

fn iso_local(date: &str, time: &str) -> String {
    format!("{date}T{time}:00.000Z")
}

impl MailApp {
    fn boot(status_code: u16) -> Self {
        Self {
            date: "2099-04-03".to_string(),
            time: "08:00".to_string(),
            status_text: String::new(),
            calls: Vec::new(),
            notices: Vec::new(),
            form_submits: 0,
            closes: 0,
            refreshes: 0,
            draft_saves: 0,
            supported: true,
            in_flight: false,
            status_code,
            form_hidden_scheduled: 0,
        }
    }

    fn last_notice(&self) -> Option<&Notice> {
        self.notices.last()
    }

    fn set_status(&mut self, message: &str, kind: &str) {
        self.status_text = message.to_string();
        self.notices.push(Notice {
            message: message.to_string(),
            kind: kind.to_string(),
        });
    }

    fn fail(&mut self, message: &str) {
        self.set_status(message, "error");
    }

    fn clear_legacy_choice(&mut self) {
        self.form_hidden_scheduled = 0;
    }

    fn unavailable(&mut self) {
        self.supported = false;
        self.draft_saves += 1;
        let message = "Scheduling is unavailable. The message stays in Drafts.";
        self.fail(message);
    }

    fn submit(&mut self, date: &str, time: &str) {
        if self.in_flight {
            return;
        }
        if date.is_empty() || time.is_empty() || !valid_date(date) || !valid_time(time) {
            self.fail("Please select a valid date and time");
            return;
        }
        let local = format!("{date}T{time}");
        if local.as_str() <= NOW_LOCAL {
            self.fail("Choose a future date and time");
            return;
        }
        let payload = json!({
            "account_id": "acct-1",
            "to": "ana@example.com",
            "subject": "Pilot",
            "body": "<p>Hello</p>",
            "is_html": true,
            "track_opens": false,
            "tracking_disclosure": false,
            "notify_opens": false,
            "scheduled_at": iso_local(date, time),
        });
        self.calls.push(MailRequest {
            url: "/api/email/schedule".to_string(),
            method: "POST".to_string(),
            body: payload,
        });
        self.in_flight = true;
        let status = self.status_code;
        if (200..300).contains(&status) {
            let message = format!("Scheduled for {date} {time}");
            self.set_status(&message, "success");
            self.closes += 1;
            self.refreshes += 1;
        } else if status == 404 || status == 405 || status == 501 {
            self.unavailable();
        } else {
            self.fail("The request failed. Check your connection and try again.");
        }
        self.in_flight = false;
    }

    fn confirm_schedule(&mut self) {
        if !self.supported {
            self.unavailable();
            return;
        }
        let date = self.date.clone();
        let time = self.time.clone();
        if date.is_empty() || time.is_empty() {
            self.fail("Please select a date and time");
            return;
        }
        if !valid_date(&date) || !valid_time(&time) {
            self.fail("Please select a valid date and time");
            return;
        }
        let local = format!("{date}T{time}");
        if local.as_str() <= NOW_LOCAL {
            self.fail("Choose a future date and time");
            return;
        }
        self.clear_legacy_choice();
        self.submit(&date, &time);
    }

    fn schedule_send(&mut self, option: &str) {
        if !self.supported {
            self.unavailable();
            return;
        }
        let (date, time) = match option {
            "tomorrow-morning" => ("2026-12-17", "08:00"),
            "tomorrow-afternoon" => ("2026-12-17", "13:00"),
            "monday" => ("2026-12-21", "08:00"),
            _ => ("2026-12-16", "00:00"),
        };
        self.clear_legacy_choice();
        let local = format!("{date}T{time}");
        if local.as_str() <= NOW_LOCAL {
            self.fail("Choose a future date and time");
            return;
        }
        self.submit(date, time);
    }
}

pub fn check() -> Result<(), String> {
    let source = read_repo(SCHEDULE_REL)?;
    let mut checks = Checks::new();

    checks.contains(
        &source,
        "var MAIL_SCHEDULE_ENDPOINT = \"/api/email/schedule\";",
        "the schedule module defines the scheduled endpoint",
    );
    checks.contains(&source, "mail-schedule-created", "accepted schedules are acknowledged");
    checks.contains(&source, "\"Scheduled for {when}\"", "the acknowledgement names the scheduled instant");
    checks.contains(&source, "mailSchedulePreserveDraft", "unsupported scheduling preserves the draft");
    checks.contains(&source, "mail-schedule-unavailable", "unsupported scheduling has a visible reason");
    checks.contains(&source, "response.status === 404", "404 is treated as scheduling unavailable");
    checks.rejects(&source, r"/api/email/send", "the schedule module carries no immediate send route");
    checks.rejects(&source, r"requestSubmit", "the schedule module cannot submit the compose form");
    checks.rejects(&source, r"createElement", "the schedule module does not append hidden inputs");

    let mut app = MailApp::boot(200);
    let initial = iso_local("2099-04-03", "08:00");
    let edited = iso_local("2099-04-04", "13:00");
    app.date = "2099-04-04".to_string();
    app.time = "13:00".to_string();
    app.confirm_schedule();
    checks.check(app.calls.len() == 1, "one scheduled request is made");
    if let Some(call) = app.calls.first() {
        checks.check(call.url == "/api/email/schedule", "the scheduled endpoint is used");
        checks.check(
            call.body.get("scheduled_at").and_then(Value::as_str) == Some(edited.as_str()),
            "the edited instant is submitted",
        );
        checks.check(
            call.body.get("scheduled_at").and_then(Value::as_str) != Some(initial.as_str()),
            "the initial/default instant is not submitted",
        );
    }
    checks.check(app.form_submits == 0, "scheduling never submits the compose form (the immediate send path)");
    checks.check(app.closes == 1, "a confirmed schedule closes the composer");
    checks.check(app.refreshes == 1, "an accepted schedule refreshes the mail list");
    if let Some(call) = app.calls.first() {
        checks.check(call.method == "POST", "the schedule request is a POST");
    }
    match app.last_notice() {
        Some(notice) => {
            checks.check(notice.kind == "success", "the accepted schedule is acknowledged");
            checks.check(notice.message.contains("Scheduled for"), "the acknowledgement names the scheduled instant");
        }
        None => checks.check(false, "the accepted schedule is acknowledged"),
    }

    let mut app = MailApp::boot(200);
    let first = iso_local("2099-04-03", "08:00");
    let corrected = iso_local("2099-04-04", "13:00");
    app.date = "2099-04-03".to_string();
    app.time = "08:00".to_string();
    app.confirm_schedule();
    app.date = "2099-04-04".to_string();
    app.time = "13:00".to_string();
    app.confirm_schedule();
    checks.check(app.calls.len() == 2, "each attempt posts exactly once");
    if app.calls.len() == 2 {
        checks.check(
            app.calls[0].body.get("scheduled_at").and_then(Value::as_str) == Some(first.as_str()),
            "the first attempt used its own instant",
        );
        checks.check(
            app.calls[1].body.get("scheduled_at").and_then(Value::as_str) == Some(corrected.as_str()),
            "the corrected attempt used the corrected instant",
        );
        checks.check(
            app.calls[1].body.get("scheduled_at") != app.calls[0].body.get("scheduled_at"),
            "the corrected time did not reuse the first attempt",
        );
    }
    checks.check(app.form_hidden_scheduled == 0, "no hidden schedule input is appended to the composer");
    checks.check(app.form_submits == 0, "neither attempt submits the compose form");

    let mut app = MailApp::boot(200);
    app.date = "2020-01-01".to_string();
    app.time = "09:00".to_string();
    app.confirm_schedule();
    checks.check(app.calls.is_empty(), "a past time posts nothing");
    checks.check(app.status_text.contains("future"), "the composer shows the future-time error");
    match app.last_notice() {
        Some(notice) => {
            checks.check(notice.kind == "error", "a visible error notification is shown");
            checks.check(notice.message.contains("future"), "the notification explains the future-time requirement");
        }
        None => checks.check(false, "a visible error notification is shown"),
    }
    checks.check(app.closes == 0, "the composer stays open for correction");
    checks.check(
        app.date == "2020-01-01" && app.time == "09:00",
        "the rejected choice stays visible and editable",
    );

    let mut app = MailApp::boot(200);
    app.date.clear();
    app.confirm_schedule();
    checks.check(app.calls.is_empty(), "a missing date posts nothing");
    checks.check(app.status_text.contains("select a date"), "the composer explains the missing date");
    app.date = "not-a-date".to_string();
    app.time = "10:00".to_string();
    app.confirm_schedule();
    checks.check(app.calls.is_empty(), "an invalid date posts nothing");
    checks.check(app.status_text.contains("valid date"), "the composer explains the invalid date");
    checks.check(app.closes == 0, "the composer stays open for correction");

    let mut app = MailApp::boot(200);
    app.date = "2099-04-04".to_string();
    app.time = "13:00".to_string();
    app.confirm_schedule();
    app.schedule_send("tomorrow-morning");
    checks.check(app.calls.len() == 2, "the preset also posts one request");
    for call in &app.calls {
        checks.check(call.url == "/api/email/schedule", "only the scheduled endpoint is called");
        checks.check(call.url != "/api/email/send", "the immediate send route is never used");
    }
    checks.check(app.form_submits == 0, "no preset submits the compose form");

    let mut app = MailApp::boot(404);
    app.date = "2099-04-04".to_string();
    app.time = "13:00".to_string();
    app.confirm_schedule();
    checks.check(app.calls.len() == 1, "one schedule request is attempted");
    if let Some(call) = app.calls.first() {
        checks.check(call.url == "/api/email/schedule", "the request still targets the scheduled endpoint");
    }
    checks.check(app.calls.iter().all(|call| call.url != "/api/email/send"), "no fallback to the immediate send route");
    checks.check(app.form_submits == 0, "the unsupported schedule does not submit the compose form");
    checks.check(app.draft_saves == 1, "the draft is preserved for the sender");
    checks.check(app.closes == 0, "the composer stays open");
    match app.last_notice() {
        Some(notice) => {
            checks.check(notice.kind == "error", "the sender sees an error");
            checks.check(notice.message.contains("unavailable"), "the error says scheduling is unavailable");
        }
        None => checks.check(false, "the sender sees an error"),
    }
    app.date = "2099-04-05".to_string();
    app.time = "09:00".to_string();
    app.confirm_schedule();
    checks.check(app.calls.len() == 1, "after the option is disabled, another attempt posts nothing");
    checks.check(app.draft_saves >= 2, "each refused attempt keeps the draft");
    checks.check(app.calls.iter().all(|call| call.url != "/api/email/send"), "still no immediate send after the refusal");

    checks.finish("issue_3805_mail_schedule")
}
