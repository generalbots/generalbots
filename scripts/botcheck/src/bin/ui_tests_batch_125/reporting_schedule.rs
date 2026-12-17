//! Rust port of the schedule assertions in
//! botui/ui/suite/tests/webtest-sheet-reporting/11_reporting_more.js
//! (mapped from 57_reporting_schedule.js behaviour).
use super::reporting_model::{parse_range, StateStore};
use super::support::{require_all, require_text, suite};
use regex::Regex;
use serde_json::{json, Value};
const SCHED_SRC: &str = "sheet/js/modules-sheet-advanced/57_reporting_schedule.js";
const FORMATS: &[&str] = &["PDF", "XLSX", "CSV"];
const FREQUENCIES: &[&str] = &["daily", "weekly", "monthly"];
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}
#[derive(Clone, Debug, PartialEq)]
pub struct LocalDate {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
}
impl LocalDate {
    pub fn new(year: i64, month: i64, day: i64, hour: i64, minute: i64) -> Self {
        LocalDate { year, month, day, hour, minute }
    }
    fn minutes(&self) -> i64 {
        days_from_civil(self.year, self.month + 1, self.day) * 1440 + self.hour * 60 + self.minute
    }
    fn day_of_week(&self) -> i64 {
        (days_from_civil(self.year, self.month + 1, self.day) + 4).rem_euclid(7)
    }
    fn add_days(&self, count: i64) -> LocalDate {
        let days = days_from_civil(self.year, self.month + 1, self.day) + count;
        let (year, month_one, day) = civil_from_days(days);
        LocalDate {
            year,
            month: month_one - 1,
            day,
            hour: self.hour,
            minute: self.minute,
        }
    }
    fn with_day(&self, day: i64) -> LocalDate {
        LocalDate { day, ..self.clone() }
    }
    fn next_month(&self) -> LocalDate {
        if self.month == 11 {
            LocalDate { year: self.year + 1, month: 0, ..self.clone() }
        } else {
            LocalDate { month: self.month + 1, ..self.clone() }
        }
    }
}
fn text_field(policy: &Value, key: &str) -> String {
    match policy.get(key) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    }
}
fn number_field(policy: &Value, key: &str) -> f64 {
    match policy.get(key) {
        Some(Value::Number(number)) => match number.as_f64() {
            Some(value) => value,
            None => f64::NAN,
        },
        Some(Value::String(text)) => match text.trim().parse::<f64>() {
            Ok(value) => value,
            Err(_) => f64::NAN,
        },
        Some(Value::Null) => 0.0,
        _ => f64::NAN,
    }
}
pub fn recipients(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}
fn valid_email(mail: &str) -> bool {
    let (local, domain) = match mail.split_once('@') {
        Some(found) => found,
        None => return false,
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    for ch in local.chars() {
        if ch.is_whitespace() || ch == ',' || ch == '@' {
            return false;
        }
    }
    for ch in domain.chars() {
        if ch.is_whitespace() || ch == ',' || ch == '@' {
            return false;
        }
    }
    match domain.rfind('.') {
        Some(at) => at > 0 && at + 1 < domain.len(),
        None => false,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct PolicyValidation {
    pub ok: bool,
    pub errors: Vec<String>,
}
pub fn validate_policy(policy: &Value) -> PolicyValidation {
    let mut errors = Vec::new();
    if text_field(policy, "name").trim().is_empty() {
        errors.push("sheet-rpt-policy-name-missing".to_string());
    }
    let range = text_field(policy, "sourceRange").trim().to_string();
    if parse_range(Some(range.as_str())).is_none() {
        errors.push("sheet-rpt-invalid-range".to_string());
    }
    let format = text_field(policy, "format");
    if !FORMATS.contains(&format.as_str()) {
        errors.push("sheet-rpt-policy-format-invalid".to_string());
    }
    let frequency = text_field(policy, "frequency");
    if !FREQUENCIES.contains(&frequency.as_str()) {
        errors.push("sheet-rpt-policy-frequency-invalid".to_string());
    }
    let list = recipients(&text_field(policy, "recipientList"));
    if list.is_empty() || list.iter().any(|mail| !valid_email(mail)) {
        errors.push("sheet-rpt-policy-recipients-invalid".to_string());
    }
    PolicyValidation { ok: errors.is_empty(), errors }
}
pub fn next_run(policy: &Value, from: Option<LocalDate>) -> Option<LocalDate> {
    let frequency = text_field(policy, "frequency");
    if !FREQUENCIES.contains(&frequency.as_str()) {
        return None;
    }
    let now = match from {
        Some(found) => found,
        None => return None,
    };
    let mut date = LocalDate::new(now.year, now.month, now.day, 7, 0);
    if frequency == "daily" {
        if date.minutes() <= now.minutes() {
            date = date.add_days(1);
        }
        return Some(date);
    }
    if frequency == "weekly" {
        let raw = number_field(policy, "dayOfWeek");
        let mut target = raw as i64;
        if !raw.is_finite() || raw.fract() != 0.0 || target < 0 || target > 6 {
            target = 1;
        }
        let mut delta = (target - date.day_of_week() + 7) % 7;
        if delta == 0 && date.minutes() <= now.minutes() {
            delta = 7;
        }
        return Some(date.add_days(delta));
    }
    let raw_day = number_field(policy, "dayOfMonth");
    let mut day_of_month = raw_day as i64;
    if !raw_day.is_finite() || raw_day.fract() != 0.0 || day_of_month < 1 || day_of_month > 28 {
        day_of_month = 1;
    }
    date = date.with_day(day_of_month);
    if date.minutes() <= now.minutes() {
        date = date.next_month().with_day(day_of_month);
    }
    Some(date)
}
#[derive(Clone, Debug, PartialEq)]
pub struct Policy {
    pub id: String,
    pub name: String,
    pub source_range: String,
    pub format: String,
    pub frequency: String,
    pub day_of_week: i64,
    pub day_of_month: i64,
    pub recipient_list: String,
    pub enabled: bool,
}
pub fn add_policy(store: &mut StateStore, fields: &Value) -> Result<Policy, PolicyValidation> {
    let valid = validate_policy(fields);
    if !valid.ok {
        return Err(valid);
    }
    let name: String = text_field(fields, "name").trim().chars().take(80).collect();
    let source_range = text_field(fields, "sourceRange").trim().to_uppercase();
    let day_of_week = number_field(fields, "dayOfWeek") as i64;
    let day_of_month = number_field(fields, "dayOfMonth") as i64;
    let enabled = match fields.get("enabled") {
        Some(Value::Bool(flag)) => *flag,
        _ => false,
    };
    let policy = Policy {
        id: "policy-abc123-50000".to_string(),
        name,
        source_range: source_range.clone(),
        format: text_field(fields, "format"),
        frequency: text_field(fields, "frequency"),
        day_of_week,
        day_of_month,
        recipient_list: recipients(&text_field(fields, "recipientList")).join(", "),
        enabled,
    };
    let stored = json!({
        "id": policy.id.clone(), "name": policy.name.clone(), "sourceRange": source_range.clone(),
        "format": policy.format.clone(), "frequency": policy.frequency.clone(),
        "dayOfWeek": policy.day_of_week, "dayOfMonth": policy.day_of_month,
        "recipientList": policy.recipient_list.clone(), "enabled": policy.enabled
    });
    store.mutate(move |state| {
        if let Some(list) = state.get_mut("schedules").and_then(|v| v.as_array_mut()) {
            list.push(stored);
        }
    });
    Ok(policy)
}
pub fn remove_policy(store: &mut StateStore, id: &str) {
    store.mutate(|state| {
        if let Some(list) = state.get_mut("schedules").and_then(|v| v.as_array_mut()) {
            list.retain(|item| item.get("id").and_then(|v| v.as_str()) != Some(id));
        }
    });
}
#[test]
fn reporting_schedule_formats_and_validate_policy() {
    assert_eq!(FORMATS, &["PDF", "XLSX", "CSV"][..]);
    assert_eq!(FREQUENCIES, &["daily", "weekly", "monthly"][..]);
    let valid = validate_policy(&json!({
        "name": "<report>", "sourceRange": "A1:H60", "format": "PDF",
        "frequency": "daily", "recipientList": "a@example.com, b@example.com"
    }));
    assert!(valid.ok);
    assert!(valid.errors.is_empty());
    let empty = validate_policy(&json!({}));
    assert!(!empty.ok);
    assert_eq!(
        empty.errors,
        vec![
            "sheet-rpt-policy-name-missing",
            "sheet-rpt-invalid-range",
            "sheet-rpt-policy-format-invalid",
            "sheet-rpt-policy-frequency-invalid",
            "sheet-rpt-policy-recipients-invalid",
        ]
    );
    let bad_mail = validate_policy(&json!({
        "name": "<r>", "sourceRange": "A1:B2", "format": "CSV",
        "frequency": "weekly", "recipientList": "not-an-address"
    }));
    assert!(!bad_mail.ok);
    assert_eq!(bad_mail.errors.len(), 1);
    let src = suite(SCHED_SRC);
    require_all(
        &src,
        &[
            "var FORMATS = [\"PDF\", \"XLSX\", \"CSV\"];",
            "var FREQUENCIES = [\"daily\", \"weekly\", \"monthly\"];",
            "function validatePolicy(policy) {",
            "errors.push({ key: \"sheet-rpt-policy-name-missing\", fallback: \"Enter a report name.\" });",
            "errors.push({ key: \"sheet-rpt-policy-format-invalid\", fallback: \"Choose PDF, XLSX or CSV.\" });",
            "errors.push({ key: \"sheet-rpt-policy-frequency-invalid\", fallback: \"Choose daily, weekly or monthly.\" });",
            "errors.push({ key: \"sheet-rpt-policy-recipients-invalid\", fallback: \"Enter at least one valid email address.\" });",
            "return { ok: errors.length === 0, errors: errors };",
            "FORMATS: FORMATS,",
            "FREQUENCIES: FREQUENCIES,",
        ],
        "schedule formats/validatePolicy contract",
    );
    require_text(
        &src,
        r#"if (!list.length || list.some(function (mail) { return !/^[^\s@,]+@[^\s@,]+\.[^\s@,]+$/.test(mail); })) {"#,
        "recipient email regex contract",
    );
}
#[test]
fn reporting_schedule_add_and_remove_policy() {
    let mut store = StateStore::new("sheet-A");
    let fields = json!({
        "name": "  <r>  ", "sourceRange": " a1:b2 ", "format": "XLSX",
        "frequency": "monthly", "dayOfWeek": "3", "dayOfMonth": "15",
        "recipientList": " a@example.com ,, b@example.com ", "enabled": true
    });
    let result = match add_policy(&mut store, &fields) {
        Ok(found) => found,
        Err(_) => {
            assert!(false, "valid policy must be accepted");
            return;
        }
    };
    assert_eq!(result.source_range, "A1:B2");
    assert_eq!(result.recipient_list, "a@example.com, b@example.com");
    assert_eq!(result.day_of_week, 3);
    assert_eq!(result.day_of_month, 15);
    assert!(result.enabled);
    let id_rx = match Regex::new(r"^policy-[a-z0-9]+-[a-z0-9]+$") {
        Ok(rx) => rx,
        Err(_) => {
            assert!(false, "bad policy id regex");
            return;
        }
    };
    assert!(id_rx.is_match(&result.id), "policy id matches shipped pattern");
    let state = store.state();
    let schedules = state.get("schedules").and_then(Value::as_array);
    assert_eq!(schedules.map(|items| items.len()), Some(1));
    remove_policy(&mut store, &result.id);
    let state = store.state();
    assert_eq!(state.get("schedules").and_then(Value::as_array).map(|items| items.len()), Some(0));
    let src = suite(SCHED_SRC);
    require_all(
        &src,
        &[
            "function addPolicy(fields) {",
            "sourceRange: String(fields.sourceRange).trim().toUpperCase(),",
            "recipientList: recipients(fields.recipientList).join(\", \"),",
            "enabled: Boolean(fields.enabled),",
            "return { ok: true, policy: policy, key: \"sheet-rpt-sched-added\", fallback: \"Policy saved to the local preview.\" };",
            "function removePolicy(id) {",
            "state.schedules = state.schedules.filter(function (item) { return item.id !== id; });",
            "addPolicy: addPolicy,",
            "removePolicy: removePolicy,",
        ],
        "addPolicy/removePolicy contract",
    );
}
#[test]
fn reporting_next_run_daily_weekly_and_monthly() {
    let daily = json!({ "frequency": "daily" });
    let later = match next_run(&daily, Some(LocalDate::new(2026, 0, 2, 8, 0))) {
        Some(found) => found,
        None => {
            assert!(false, "daily run expected");
            return;
        }
    };
    assert_eq!(later.day, 3);
    assert_eq!(later.hour, 7);
    assert_eq!(later.minute, 0);
    let earlier = match next_run(&daily, Some(LocalDate::new(2026, 0, 2, 6, 0))) {
        Some(found) => found,
        None => {
            assert!(false, "daily run expected");
            return;
        }
    };
    assert_eq!(earlier.day, 2);
    assert_eq!(earlier.hour, 7);
    let from = LocalDate::new(2026, 0, 7, 8, 0);
    assert_eq!(from.day_of_week(), 3);
    let monday = match next_run(&json!({ "frequency": "weekly", "dayOfWeek": "1" }), Some(from.clone())) {
        Some(found) => found,
        None => {
            assert!(false, "weekly run expected");
            return;
        }
    };
    assert_eq!(monday.day_of_week(), 1);
    assert_eq!(monday.day, 12);
    let rollover = match next_run(&json!({ "frequency": "weekly", "dayOfWeek": "3" }), Some(from.clone())) {
        Some(found) => found,
        None => {
            assert!(false, "weekly rollover expected");
            return;
        }
    };
    assert_eq!(rollover.day, 14);
    let invalid = match next_run(&json!({ "frequency": "weekly", "dayOfWeek": "99" }), Some(from)) {
        Some(found) => found,
        None => {
            assert!(false, "invalid weekday falls back to Monday");
            return;
        }
    };
    assert_eq!(invalid.day_of_week(), 1);
    let month_from = LocalDate::new(2026, 0, 15, 8, 0);
    let rolled = match next_run(&json!({ "frequency": "monthly", "dayOfMonth": "1" }), Some(month_from.clone())) {
        Some(found) => found,
        None => {
            assert!(false, "monthly rollover expected");
            return;
        }
    };
    assert_eq!(rolled.month, 1);
    assert_eq!(rolled.day, 1);
    let upcoming = match next_run(&json!({ "frequency": "monthly", "dayOfMonth": "20" }), Some(month_from.clone())) {
        Some(found) => found,
        None => {
            assert!(false, "upcoming monthly run expected");
            return;
        }
    };
    assert_eq!(upcoming.month, 0);
    assert_eq!(upcoming.day, 20);
    let clamped = match next_run(&json!({ "frequency": "monthly", "dayOfMonth": "31" }), Some(month_from)) {
        Some(found) => found,
        None => {
            assert!(false, "clamped monthly run expected");
            return;
        }
    };
    assert_eq!(clamped.day, 1);
    assert_eq!(next_run(&json!({}), Some(LocalDate::new(2026, 0, 1, 8, 0))), None);
    assert_eq!(next_run(&daily, None), None);
    let src = suite(SCHED_SRC);
    require_all(
        &src,
        &[
            "function nextRun(policy, from) {",
            "var now = from instanceof Date ? from : new Date(from);",
            "if (Number.isNaN(now.getTime()) || FREQUENCIES.indexOf(p.frequency) < 0) return null;",
            "date.setHours(7, 0, 0, 0);",
            "if (p.frequency === \"daily\") {",
            "if (date.getTime() <= now.getTime()) date.setDate(date.getDate() + 1);",
            "var delta = (target - date.getDay() + 7) % 7;",
            "if (delta === 0 && date.getTime() <= now.getTime()) delta = 7;",
            "if (!Number.isInteger(dayOfMonth) || dayOfMonth < 1 || dayOfMonth > 28) dayOfMonth = 1;",
            "date.setMonth(date.getMonth() + 1);",
            "nextRun: nextRun,",
        ],
        "nextRun contract",
    );
}
