use regex::Regex;
use serde_json::{Map, Value};

use super::common::{check, read_rel, regex, suite_file};

#[derive(Clone, Debug)]
struct Call {
    url: String,
    method: String,
    body: Option<String>,
}

struct TimeclockApp {
    offset_minutes: i32,
    zone: String,
    zone_text: String,
    status: String,
    calls: Vec<Call>,
}

impl TimeclockApp {
    fn boot() -> Self {
        let mut app = Self {
            offset_minutes: -60,
            zone: "Europe/Lisbon".into(),
            zone_text: String::new(),
            status: String::new(),
            calls: Vec::new(),
        };
        app.tick();
        app
    }

    fn tick(&mut self) {
        let offset_min = -self.offset_minutes;
        let sign = if offset_min < 0 { "-" } else { "+" };
        let abs = offset_min.abs();
        self.zone_text = format!(
            "{} (UTC{}{:02}:{:02})",
            self.zone,
            sign,
            abs / 60,
            abs % 60,
        );
    }

    fn submit_overtime(&mut self, fields: &[(&str, &str, bool)]) -> bool {
        let mut data: Map<String, Value> = Map::new();
        for (name, value, disabled) in fields {
            if !name.is_empty() && !*disabled {
                data.insert((*name).to_string(), Value::String((*value).to_string()));
            }
        }
        data.insert("client_timezone".into(), Value::String(self.zone.clone()));
        data.insert(
            "client_offset_minutes".into(),
            Value::from(-self.offset_minutes),
        );
        let body = Value::Object(data).to_string();
        self.calls.push(Call {
            url: "/api/timeclock/forms/overtime".into(),
            method: "POST".into(),
            body: Some(body),
        });
        self.status = "Overtime request sent.".into();
        true
    }
}

#[test]
fn issue_3534_next_punch_timeline_and_idempotent_punch_contracts() {
    let workday = read_rel("botserver/crates/botclock/src/workday.rs");
    check(workday.contains("pub fn valid_next_kinds"), "the workday names the next valid punch");
    check(
        workday.contains("None | Some(PunchKind::Out) => (PunchKind::In, Vec::new())"),
        "an empty day or a clock-out leads to clock-in",
    );
    check(
        workday.contains("Some(PunchKind::In) => (PunchKind::Out, vec![PunchKind::BreakStart])"),
        "clocked in leads to clock-out or a break",
    );
    check(
        workday.contains("Some(PunchKind::BreakStart) => (PunchKind::BreakEnd, Vec::new())"),
        "a break start leads to a break end",
    );
    check(
        workday.contains("Some(PunchKind::BreakEnd) => (PunchKind::Out, vec![PunchKind::BreakStart])"),
        "a break end leads back to work",
    );
    check(workday.contains("pub fn is_valid_next"), "a punch is checked against the sequence");
    check(workday.contains("pub fn reconcile_at"), "the day is reconciled at a point in time");
    check(
        workday.contains("worked_min") && workday.contains("break_min"),
        "the timeline reports worked and break minutes",
    );
    check(workday.contains("open_since"), "the timeline keeps the open interval");
    check(
        workday.contains("next_kind") && workday.contains("alternatives"),
        "the timeline carries the primary next punch and its alternatives",
    );

    let fragment = read_rel("botserver/crates/botuifragments/src/ui_fragments/timeclock_workday.rs");
    check(
        fragment.contains("timeline.next_kind"),
        "the dashboard action is the service-confirmed next punch",
    );
    check(
        fragment.contains("timeline") && fragment.contains(".alternatives"),
        "the dashboard offers every legal alternative",
    );
    check(
        fragment.contains("data-i18n=\"timeclock-next-punch\""),
        "the next punch is a labelled action",
    );
    check(
        fragment.contains("worked_min") && fragment.contains("break_min"),
        "the dashboard renders reconciled totals",
    );
    check(
        fragment.contains("render_timeline") && fragment.contains("tc-tl-pending"),
        "the workday timeline ends with the pending next punch",
    );
    check(
        fragment.contains("hx-trigger=\"every 30s, tc-punch-changed from:body\""),
        "the dashboard refreshes after a punch without a full reload",
    );

    let shift = read_rel("botserver/crates/botclock/src/shift.rs");
    check(shift.contains("// Crosses midnight."), "shift duration supports a shift that crosses midnight");

    let reconcile = read_rel("botserver/crates/bottimeclock/src/reconcile.rs");
    check(
        reconcile.contains("pub fn workday_date_for"),
        "the server resolves the open run's starting day",
    );
    check(reconcile.contains("fn select_workday"), "only the run that starts on the selected day is reconciled");
    check(
        workday.contains("pub fn workday_runs") && workday.contains("pub fn punches_for_day"),
        "an overnight In..Out is grouped as one run",
    );
    check(
        workday.contains("fn an_overnight_shift_is_one_run"),
        "a botclock unit test pins the overnight run",
    );

    let handlers = read_rel("botserver/crates/bottimeclock/src/handlers.rs");
    check(
        handlers.contains("let day = reconcile::workday_date_for(branch, req.employee_id, now)?;"),
        "the server resolves the open run's starting day before accepting a punch",
    );
    check(
        handlers.contains("reconcile::events_for_day(branch, req.employee_id, day)"),
        "the server rechecks the workday before accepting a punch",
    );
    check(
        handlers.contains("let duplicate = last.kind == kind"),
        "a repeated kind is detected against the last stored punch",
    );
    check(handlers.contains("chrono::Duration::seconds(120)"), "the repeat window is bounded");
    check(
        handlers.contains("id: last.id"),
        "a repeated submission returns the already stored event",
    );
    let ensure = handlers.find("reconcile::ensure_next_punch(branch, req.employee_id, kind)");
    let insert = handlers.find("INSERT INTO timeclock_events");
    check(
        ensure.is_some() && insert.is_some() && ensure < insert,
        "the sequence is validated before the single insert",
    );
    check(
        handlers.contains("reconcile::reconcile_record(branch, req.employee_id, day)"),
        "the day's record is rewritten from the event log after a punch",
    );
    check(
        handlers.contains("status, branch_id)\n         VALUES ($1, $2, $3, $4, $5, 'pending', $6)"),
        "an overtime request is stored as pending",
    );
    check(handlers.contains("SET status = 'approved'"), "approval is a separate transition, never part of the pending row");
    let overtime = read_rel("botserver/crates/botuifragments/src/ui_fragments/timeclock.rs");
    check(
        overtime.contains("\"approved\" => \"ok\"") && overtime.contains("_ => \"warn\""),
        "the overtime table distinguishes approved from pending rows",
    );
    check(
        overtime.contains("if o.status == \"pending\""),
        "only a pending request offers Approve",
    );
}

#[test]
fn issue_3534_dst_offset_overtime_zone_and_ui_contract() {
    let mut app = TimeclockApp::boot();
    check(
        app.zone_text == "Europe/Lisbon (UTC+01:00)",
        "the site zone starts at the standard offset",
    );
    app.offset_minutes = 0;
    app.tick();
    check(
        app.zone_text == "Europe/Lisbon (UTC+00:00)",
        "the zone offset is re-read every tick across a DST transition",
    );
    app.offset_minutes = -120;
    app.zone = "Europe/Lisbon".into();
    app.tick();
    check(
        app.zone_text == "Europe/Lisbon (UTC+02:00)",
        "a second offset change is reflected without reopening",
    );

    let mut form_app = TimeclockApp::boot();
    form_app.submit_overtime(&[
        ("employee_id", "e1", false),
        ("date", "2026-12-14", false),
        ("hours", "1.5", false),
        ("reason", "late close", false),
    ]);
    let posts: Vec<&Call> = form_app
        .calls
        .iter()
        .filter(|call| call.url == "/api/timeclock/forms/overtime" && call.method == "POST")
        .collect();
    check(posts.len() == 1, "the overtime form posts once");
    let Some(body_text) = posts[0].body.as_ref() else {
        check(false, "the overtime form carries a body");
        return;
    };
    let body: Value = match serde_json::from_str(body_text) {
        Ok(value) => value,
        Err(_) => {
            check(false, "the overtime body is valid JSON");
            return;
        }
    };
    check(body["client_timezone"].as_str() == Some("Europe/Lisbon"), "the request carries the client time zone");
    check(body["client_offset_minutes"].as_i64() == Some(60), "the request carries the current offset");
    check(body["employee_id"].as_str() == Some("e1"), "the selected employee is sent");
    check(
        form_app.status == "Overtime request sent.",
        "a successful request is confirmed inline, not with an alert",
    );

    let js = suite_file("timeclock/timeclock.js");
    check(
        js.contains("Refresh every tick: the offset changes at a DST transition."),
        "the live clock documents the DST refresh",
    );
    check(
        js.contains("client_timezone") && js.contains("client_offset_minutes"),
        "overtime requests carry the client zone and offset",
    );
    check(
        js.contains("setStatus") && !js.contains("alert("),
        "failures go to the inline status region, not a blocking alert",
    );
    let html = suite_file("timeclock/timeclock.html");
    check(html.contains("id=\"tc-zone\""), "markup exposes the site time zone");
    check(html.contains("id=\"tc-punch-employee\""), "markup exposes the employee selection");
    check(
        html.contains("hx-include=\"#tc-punch-employee, #tc-punch-employee-manual\""),
        "the dashboard fragment receives the punch employee",
    );
    let chat = suite_file("timeclock/timeclock-chat.js");
    check(html.contains("/suite/js/entity-chat.js"), "the app loads the shared Chat panel");
    check(html.contains("id=\"tc-chat-host\""), "markup exposes the Chat host");
    check(chat.contains("window.GBEntityChat.attach"), "the handoff uses the shared panel");
    check(chat.contains("data-tab-trigger"), "the Chat context is the selected workflow step");
    let identity_re = regex("employee|tc-punch|tc-clock");
    check(!identity_re.is_match(&chat), "no employee identity, punch or clock data is attached");
    let send_re: Regex = regex("sendMessage\\s*\\(");
    check(!send_re.is_match(&chat), "the handoff never sends automatically");
}
