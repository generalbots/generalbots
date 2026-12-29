//! Shared report-schedule time rules (#4841).
//!
//! This module is compiled both into the native server and into the standalone
//! `report-wasm` leaf crate. It keeps the recurrence calculation, named IANA
//! time zone resolution and the DST policy in one place so the browser worker,
//! its rules fallback and the server agree on every due slot.
//!
//! Policy for wall-clock times that do not exist (spring-forward gap) or exist
//! twice (fall-back overlap):
//!
//! * `skipped_policy = "skip"` (default): a missing wall time never fires on
//!   that day; the next matching day is used.
//! * `skipped_policy = "next"`: the run shifts to the first valid instant after
//!   the gap (for example 02:30 becomes 03:00 on a one-hour spring forward).
//! * `repeated_policy = "first"` (default): the earlier UTC instant is used and
//!   the repeated wall time fires once, never twice.
//! * `repeated_policy = "second"`: the later UTC instant is used.

use std::str::FromStr;

use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc,
};
use chrono_tz::Tz;

pub const DEFAULT_REPORT_TIMEZONE: &str = "UTC";
pub const DEFAULT_SKIPPED_POLICY: &str = "skip";
pub const DEFAULT_REPEATED_POLICY: &str = "first";
pub const MAX_SEARCH_DAYS: i64 = 370;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportScheduleTimePolicy {
    pub frequency: String,
    pub time_of_day: String,
    pub day_of_week: Option<i32>,
    pub day_of_month: Option<i32>,
    pub timezone: String,
    pub skipped_policy: String,
    pub repeated_policy: String,
}

impl ReportScheduleTimePolicy {
    pub fn new(
        frequency: impl Into<String>,
        time_of_day: impl Into<String>,
        day_of_week: Option<i32>,
        day_of_month: Option<i32>,
        timezone: impl Into<String>,
    ) -> Self {
        Self {
            frequency: frequency.into(),
            time_of_day: time_of_day.into(),
            day_of_week,
            day_of_month,
            timezone: timezone.into(),
            skipped_policy: DEFAULT_SKIPPED_POLICY.to_string(),
            repeated_policy: DEFAULT_REPEATED_POLICY.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportOccurrencePreview {
    pub next_ms: i64,
    pub next_local: String,
    pub timezone: String,
    pub skipped: bool,
    pub repeated: bool,
    pub skipped_policy: String,
    pub repeated_policy: String,
}

pub fn parse_report_timezone(raw: &str) -> Result<Tz, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Tz::UTC);
    }
    Tz::from_str(trimmed).map_err(|_| "invalid-timezone".to_string())
}

fn parse_time_of_day(raw: &str) -> Result<NaiveTime, String> {
    let trimmed = raw.trim();
    let (hour, minute) = trimmed
        .split_once(':')
        .ok_or_else(|| "invalid-time".to_string())?;
    if hour.len() != 2 || minute.len() != 2 {
        return Err("invalid-time".to_string());
    }
    let hour: u32 = hour.parse().map_err(|_| "invalid-time".to_string())?;
    let minute: u32 = minute.parse().map_err(|_| "invalid-time".to_string())?;
    if hour > 23 || minute > 59 {
        return Err("invalid-time".to_string());
    }
    NaiveTime::from_hms_opt(hour, minute, 0).ok_or_else(|| "invalid-time".to_string())
}

fn normalized_policies(policy: &ReportScheduleTimePolicy) -> (String, String) {
    let skipped = match policy.skipped_policy.trim().to_ascii_lowercase().as_str() {
        "next" | "shift" | "next-valid" => "next",
        _ => DEFAULT_SKIPPED_POLICY,
    };
    let repeated = match policy.repeated_policy.trim().to_ascii_lowercase().as_str() {
        "second" | "later" => "second",
        _ => DEFAULT_REPEATED_POLICY,
    };
    (skipped.to_string(), repeated.to_string())
}

pub fn validate_report_time_policy(policy: &ReportScheduleTimePolicy) -> Result<(), String> {
    match policy.frequency.trim().to_ascii_lowercase().as_str() {
        "daily" | "weekly" | "monthly" => {}
        _ => return Err("invalid-frequency".to_string()),
    }
    parse_time_of_day(&policy.time_of_day)?;
    parse_report_timezone(&policy.timezone)?;
    if let Some(weekday) = policy.day_of_week {
        if !(0..=6).contains(&weekday) {
            return Err("invalid-weekday".to_string());
        }
    }
    if let Some(day) = policy.day_of_month {
        if !(1..=28).contains(&day) {
            return Err("invalid-day-of-month".to_string());
        }
    }
    let skipped = policy.skipped_policy.trim().to_ascii_lowercase();
    if !skipped.is_empty() && !matches!(skipped.as_str(), "skip" | "next" | "shift" | "next-valid") {
        return Err("invalid-skipped-policy".to_string());
    }
    let repeated = policy.repeated_policy.trim().to_ascii_lowercase();
    if !repeated.is_empty() && !matches!(repeated.as_str(), "first" | "second" | "later") {
        return Err("invalid-repeated-policy".to_string());
    }
    Ok(())
}

fn day_matches(policy: &ReportScheduleTimePolicy, date: NaiveDate) -> bool {
    match policy.frequency.trim().to_ascii_lowercase().as_str() {
        "daily" => true,
        "weekly" => {
            let target = policy.day_of_week.unwrap_or(1).clamp(0, 6);
            date.weekday().num_days_from_sunday() as i32 == target
        }
        "monthly" => {
            let target = policy.day_of_month.unwrap_or(1).clamp(1, 28);
            date.day() as i32 == target
        }
        _ => false,
    }
}

fn resolve_local(
    tz: Tz,
    local: NaiveDateTime,
) -> LocalResult<DateTime<Tz>> {
    tz.from_local_datetime(&local)
}

/// First valid instant after a spring-forward gap, plus its local wall time.
fn gap_end(tz: Tz, local: NaiveDateTime) -> Option<(DateTime<Utc>, NaiveDateTime)> {
    for minutes in 1..=1440_i64 {
        let candidate = local + Duration::minutes(minutes);
        if let LocalResult::Single(dt) = resolve_local(tz, candidate) {
            return Some((dt.with_timezone(&Utc), candidate.with_second(0)?.with_nanosecond(0)?));
        }
        if let LocalResult::Ambiguous(first, _) = resolve_local(tz, candidate) {
            return Some((
                first.with_timezone(&Utc),
                candidate.with_second(0)?.with_nanosecond(0)?,
            ));
        }
    }
    None
}

/// Computes the next occurrence strictly after `now_ms` for a schedule policy.
pub fn preview_report_occurrence(
    policy: &ReportScheduleTimePolicy,
    now_ms: i64,
) -> Result<ReportOccurrencePreview, String> {
    validate_report_time_policy(policy)?;
    let tz = parse_report_timezone(&policy.timezone)?;
    let time = parse_time_of_day(&policy.time_of_day)?;
    let now = Utc
        .timestamp_millis_opt(now_ms)
        .single()
        .ok_or_else(|| "invalid-now".to_string())?;
    let (skipped_policy, repeated_policy) = normalized_policies(policy);
    let local_now = now.with_timezone(&tz).naive_local();
    let start_date = local_now.date();

    for offset in 0..=MAX_SEARCH_DAYS {
        let Some(date) = start_date.checked_add_signed(Duration::days(offset)) else {
            break;
        };
        if !day_matches(policy, date) {
            continue;
        }
        let local = NaiveDateTime::new(date, time);
        match resolve_local(tz, local) {
            LocalResult::Single(dt) => {
                let utc = dt.with_timezone(&Utc);
                if utc > now {
                    return Ok(finish_preview(
                        utc,
                        tz,
                        skipped_policy,
                        repeated_policy,
                        false,
                        false,
                    ));
                }
            }
            LocalResult::Ambiguous(first, second) => {
                let a = first.with_timezone(&Utc);
                let b = second.with_timezone(&Utc);
                let (early, late) = if a <= b { (a, b) } else { (b, a) };
                let chosen = if repeated_policy == "second" { late } else { early };
                if chosen > now {
                    return Ok(finish_preview(
                        chosen,
                        tz,
                        skipped_policy,
                        repeated_policy,
                        false,
                        true,
                    ));
                }
            }
            LocalResult::None => {
                if skipped_policy == "next" {
                    if let Some((utc, _)) = gap_end(tz, local) {
                        if utc > now {
                            return Ok(finish_preview(
                                utc,
                                tz,
                                skipped_policy,
                                repeated_policy,
                                true,
                                false,
                            ));
                        }
                    }
                }
            }
        }
    }
    Err("no-occurrence".to_string())
}

fn finish_preview(
    next: DateTime<Utc>,
    tz: Tz,
    skipped_policy: String,
    repeated_policy: String,
    skipped: bool,
    repeated: bool,
) -> ReportOccurrencePreview {
    let local = next.with_timezone(&tz);
    ReportOccurrencePreview {
        next_ms: local.timestamp_millis(),
        next_local: local.format("%Y-%m-%dT%H:%M:%S").to_string(),
        timezone: tz.name().to_string(),
        skipped,
        repeated,
        skipped_policy,
        repeated_policy,
    }
}

/// Validates and deduplicates the recipient list in deterministic order.
pub fn normalize_report_recipients(raw: &[String]) -> Result<Vec<String>, String> {
    let mut unique = std::collections::BTreeMap::new();
    for item in raw {
        let mail = item.trim();
        if mail.is_empty() || !valid_email(mail) {
            return Err("invalid-recipients".to_string());
        }
        unique
            .entry(mail.to_ascii_lowercase())
            .or_insert_with(|| mail.to_string());
    }
    if unique.is_empty() || unique.len() > 50 {
        return Err("invalid-recipients".to_string());
    }
    Ok(unique.into_values().collect())
}

pub fn split_recipient_list(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect()
}

fn valid_email(mail: &str) -> bool {
    if mail.chars().any(|ch| ch.is_whitespace() || ch == ',') {
        return false;
    }
    let mut parts = mail.split('@');
    let Some(local) = parts.next() else {
        return false;
    };
    let Some(domain) = parts.next() else {
        return false;
    };
    if parts.next().is_some() || local.is_empty() || domain.is_empty() {
        return false;
    }
    matches!(domain.rsplit_once('.'), Some((host, suffix)) if !host.is_empty() && !suffix.is_empty())
}

#[cfg(test)]
#[path = "report_schedule_tests.rs"]
mod tests;
