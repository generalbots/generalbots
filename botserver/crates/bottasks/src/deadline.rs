//! #4301/#4303 — explicit deadline contract, timezone handling and reminder
//! planning for human Tasks.
//!
//! All-day deadlines name a civil day; the stored instant is the end of that
//! day in the task's zone so overdue/due-soon queries agree with what the owner
//! sees. Timed deadlines stay exact UTC instants.

use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, NaiveTime, TimeZone,
    Timelike, Utc,
};
use chrono_tz::Tz;
use serde_json::Value;
use uuid::Uuid;

/// Parsed incoming deadline value. `None` is an explicit clear only when the
/// PATCH decoder wraps it in `Some(None)`; this enum describes a present value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeadlinePatch {
    Clear,
    Timed {
        instant: DateTime<Utc>,
        timezone: Option<String>,
    },
    AllDay {
        date: NaiveDate,
        timezone: String,
    },
}

/// Fully resolved deadline columns persisted on `tasks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDeadline {
    pub due_date: Option<DateTime<Utc>>,
    pub due_all_day: bool,
    pub due_timezone: Option<String>,
    pub due_date_only: Option<NaiveDate>,
}

impl ResolvedDeadline {
    pub fn empty() -> Self {
        Self {
            due_date: None,
            due_all_day: false,
            due_timezone: None,
            due_date_only: None,
        }
    }

    pub fn from_stored(
        due_date: Option<DateTime<Utc>>,
        due_all_day: bool,
        due_timezone: Option<String>,
        due_date_only: Option<NaiveDate>,
    ) -> Self {
        Self {
            due_date,
            due_all_day,
            due_timezone,
            due_date_only,
        }
    }
}

/// Parses an explicit time zone name, accepting UTC and common aliases. An
/// empty value falls back to UTC only for all-day dates; timed instants keep
/// their own offset.
pub fn parse_timezone(raw: &str) -> Result<Tz, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("UTC") || trimmed == "Z" {
        return Ok(Tz::UTC);
    }
    if trimmed.eq_ignore_ascii_case("GMT") {
        return Ok(Tz::GMT);
    }
    trimmed
        .parse::<Tz>()
        .map_err(|_| "Unknown time zone".to_string())
}

fn offset_timezone(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    parse_timezone(trimmed)?;
    Ok(Some(trimmed.to_string()))
}

fn parse_date_only(raw: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok()
}

/// Resolves a `YYYY-MM-DD` civil day to the last second of that day in `zone`.
/// The resulting instant is what `due_date` stores, so `due_date < NOW()`
/// remains true only after the owner's local day has ended.
pub fn end_of_local_day(date: NaiveDate, zone: Tz) -> Result<DateTime<Utc>, String> {
    let local = date
        .and_hms_opt(23, 59, 59)
        .ok_or_else(|| "Invalid due date".to_string())?;
    let resolved = match zone.from_local_datetime(&local) {
        LocalResult::Single(value) => value,
        LocalResult::Ambiguous(earliest, _) => earliest,
        LocalResult::None => {
            // A DST jump can remove a local midnight, never 23:59:59 in the
            // zones shipped today; step back one second defensively.
            let safe = local - Duration::seconds(1);
            match zone.from_local_datetime(&safe) {
                LocalResult::Single(value) => value,
                LocalResult::Ambiguous(earliest, _) => earliest,
                LocalResult::None => return Err("Invalid due date".to_string()),
            }
        }
    };
    Ok(resolved.with_timezone(&Utc))
}

/// Converts a wall-clock local time (`YYYY-MM-DDTHH:MM[:SS]`) in `zone` to UTC.
fn wall_time_to_utc(raw: &str, zone: Tz) -> Result<DateTime<Utc>, String> {
    let trimmed = raw.trim();
    let naive = NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%dT%H:%M"))
        .or_else(|_| NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M:%S"))
        .or_else(|_| NaiveDateTime::parse_from_str(trimmed, "%Y-%m-%d %H:%M"))
        .map_err(|_| "Invalid due date".to_string())?;
    match zone.from_local_datetime(&naive) {
        LocalResult::Single(value) => Ok(value.with_timezone(&Utc)),
        LocalResult::Ambiguous(earliest, _) => Ok(earliest.with_timezone(&Utc)),
        LocalResult::None => Err("Invalid due date".to_string()),
    }
}

/// Parses a JSON deadline value accepting:
/// * `null` — clear,
/// * `"YYYY-MM-DD"` — all-day in the supplied/default zone,
/// * an RFC3339 instant or a local wall time plus `timezone`,
/// * `{ "date": "YYYY-MM-DD", "timezone": "..." }` or
/// * `{ "instant": "RFC3339", "timezone": "..." }`.
pub fn parse_deadline_value(
    value: &Value,
    all_day_hint: Option<bool>,
    timezone_hint: Option<&str>,
) -> Result<DeadlinePatch, String> {
    if value.is_null() {
        return Ok(DeadlinePatch::Clear);
    }
    let hint_zone = match timezone_hint {
        Some(raw) if !raw.trim().is_empty() => Some(raw.trim().to_string()),
        _ => None,
    };
    match value {
        Value::String(raw) => {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return Ok(DeadlinePatch::Clear);
            }
            if let Some(date) = parse_date_only(trimmed) {
                let zone_name = hint_zone.unwrap_or_else(|| "UTC".to_string());
                parse_timezone(&zone_name)?;
                return Ok(DeadlinePatch::AllDay {
                    date,
                    timezone: zone_name,
                });
            }
            if let Ok(instant) = DateTime::parse_from_rfc3339(trimmed) {
                if all_day_hint == Some(true) {
                    let zone_name = hint_zone.unwrap_or_else(|| "UTC".to_string());
                    let zone = parse_timezone(&zone_name)?;
                    let local_date = instant.with_timezone(&zone).date_naive();
                    return Ok(DeadlinePatch::AllDay {
                        date: local_date,
                        timezone: zone_name,
                    });
                }
                return Ok(DeadlinePatch::Timed {
                    instant: instant.with_timezone(&Utc),
                    timezone: offset_timezone(hint_zone.as_deref().unwrap_or(""))?,
                });
            }
            if trimmed.contains('T') || trimmed.contains(' ') {
                let zone_name = hint_zone.unwrap_or_else(|| "UTC".to_string());
                let zone = parse_timezone(&zone_name)?;
                let instant = wall_time_to_utc(trimmed, zone)?;
                if all_day_hint == Some(true) {
                    return Ok(DeadlinePatch::AllDay {
                        date: instant.with_timezone(&zone).date_naive(),
                        timezone: zone_name,
                    });
                }
                return Ok(DeadlinePatch::Timed {
                    instant,
                    timezone: Some(zone_name),
                });
            }
            Err("Invalid due date".to_string())
        }
        Value::Object(map) => {
            let zone_from_obj = map
                .get("timezone")
                .or_else(|| map.get("tz"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            let zone_name = zone_from_obj.or(hint_zone).unwrap_or_else(|| "UTC".to_string());
            if let Some(date_value) = map.get("date").and_then(Value::as_str) {
                let date = parse_date_only(date_value)
                    .ok_or_else(|| "Invalid due date".to_string())?;
                parse_timezone(&zone_name)?;
                return Ok(DeadlinePatch::AllDay {
                    date,
                    timezone: zone_name,
                });
            }
            if let Some(instant_value) = map
                .get("instant")
                .or_else(|| map.get("due_date"))
                .and_then(Value::as_str)
            {
                let parsed = DateTime::parse_from_rfc3339(instant_value.trim())
                    .map_err(|_| "Invalid due date".to_string())?;
                return Ok(DeadlinePatch::Timed {
                    instant: parsed.with_timezone(&Utc),
                    timezone: offset_timezone(&zone_name)?,
                });
            }
            Err("Invalid due date".to_string())
        }
        _ => Err("Invalid due date".to_string()),
    }
}

/// Turns a parsed patch into stored columns.
pub fn resolve_deadline(patch: DeadlinePatch) -> Result<ResolvedDeadline, String> {
    match patch {
        DeadlinePatch::Clear => Ok(ResolvedDeadline::empty()),
        DeadlinePatch::Timed { instant, timezone } => Ok(ResolvedDeadline {
            due_date: Some(instant),
            due_all_day: false,
            due_timezone: timezone,
            due_date_only: None,
        }),
        DeadlinePatch::AllDay { date, timezone } => {
            let zone = parse_timezone(&timezone)?;
            let instant = end_of_local_day(date, zone)?;
            Ok(ResolvedDeadline {
                due_date: Some(instant),
                due_all_day: true,
                due_timezone: Some(timezone),
                due_date_only: Some(date),
            })
        }
    }
}

/// Effective deadline used for comparisons: stored instant.
pub fn effective_due_instant(deadline: &ResolvedDeadline) -> Option<DateTime<Utc>> {
    if deadline.due_all_day {
        let date = deadline.due_date_only?;
        let zone = deadline
            .due_timezone
            .as_deref()
            .and_then(|raw| parse_timezone(raw).ok())
            .unwrap_or(Tz::UTC);
        end_of_local_day(date, zone).ok()
    } else {
        deadline.due_date
    }
}

/// Local calendar date for display when the stored row is all-day.
pub fn display_date(
    due_date: Option<DateTime<Utc>>,
    due_all_day: bool,
    due_timezone: Option<&str>,
    due_date_only: Option<NaiveDate>,
) -> Option<NaiveDate> {
    if due_all_day {
        if due_date_only.is_some() {
            return due_date_only;
        }
        let zone = due_timezone
            .and_then(|raw| parse_timezone(raw).ok())
            .unwrap_or(Tz::UTC);
        return due_date.map(|instant| instant.with_timezone(&zone).date_naive());
    }
    due_date.map(|instant| instant.date_naive())
}

/// Resolves the create payload deadline. Omitted or null means no deadline.
pub fn resolve_create_deadline(
    value: Option<&Value>,
    all_day_hint: Option<bool>,
    timezone_hint: Option<&str>,
) -> Result<ResolvedDeadline, String> {
    match value {
        None => Ok(ResolvedDeadline::empty()),
        Some(value) => {
            let patch = parse_deadline_value(value, all_day_hint, timezone_hint)?;
            resolve_deadline(patch)
        }
    }
}

/// Resolves the PATCH deadline columns while preserving the three wire states:
/// absent keeps the stored deadline and revision; explicit `null` clears it and
/// increments the revision; a replacement parses and increments the revision.
pub fn resolve_update_deadline(
    current: &ResolvedDeadline,
    current_revision: i32,
    due_date: &Option<Option<Value>>,
    all_day: &Option<Option<bool>>,
    timezone: &Option<Option<String>>,
) -> Result<(ResolvedDeadline, i32), String> {
    let Some(inner) = due_date else {
        return Ok((current.clone(), current_revision));
    };
    let all_day_hint = match all_day {
        Some(value) => *value,
        None => None,
    };
    let timezone_hint = match timezone {
        Some(value) => value.as_deref(),
        None => None,
    };
    let resolved = match inner {
        None => ResolvedDeadline::empty(),
        Some(value) => {
            let patch = parse_deadline_value(value, all_day_hint, timezone_hint)?;
            resolve_deadline(patch)?
        }
    };
    Ok((resolved, current_revision.saturating_add(1)))
}

/// Reminder plan stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReminderStage {
    Advance,
    Grace,
    Escalation,
    Followup,
    Redistribute,
}

impl ReminderStage {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Advance => "advance",
            Self::Grace => "grace",
            Self::Escalation => "escalation",
            Self::Followup => "followup",
            Self::Redistribute => "redistribute",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "advance" => Some(Self::Advance),
            "grace" => Some(Self::Grace),
            "escalation" => Some(Self::Escalation),
            "followup" => Some(Self::Followup),
            "redistribute" => Some(Self::Redistribute),
            _ => None,
        }
    }
}

/// Approved reminder policy loaded from `task_reminder_policies`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderPolicy {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub task_id: Option<Uuid>,
    pub project_id: Option<Uuid>,
    pub scope: String,
    pub status: String,
    pub mode: String,
    pub advance_minutes: i64,
    pub grace_minutes: i64,
    pub max_attempts: i32,
    pub retry_backoff_seconds: i64,
    pub timezone: String,
    pub workday_start_minute: i32,
    pub workday_end_minute: i32,
    pub weekend_days: Vec<u32>,
    pub holidays: Vec<NaiveDate>,
    pub escalation_lead_id: Option<Uuid>,
    pub unanswered_business_minutes: i64,
    pub pause_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub approved_by: Option<Uuid>,
}

impl ReminderPolicy {
    pub fn zone(&self) -> Tz {
        parse_timezone(&self.timezone).unwrap_or(Tz::UTC)
    }

    pub fn is_active_at(&self, now: DateTime<Utc>) -> bool {
        if self.status != "active" {
            return false;
        }
        if self.pause_at.is_some_and(|at| at <= now) {
            return false;
        }
        if self.expires_at.is_some_and(|at| at <= now) {
            return false;
        }
        true
    }

    pub fn permits_transfer(&self) -> bool {
        self.mode == "delegated_transfer"
    }
}

/// One planned reminder job. `recipient` is the task owner for advance/grace
/// and the designated lead for escalation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReminderPlanItem {
    pub stage: ReminderStage,
    pub scheduled_for: DateTime<Utc>,
    pub recipient: Option<Uuid>,
}

fn is_business_day(date: NaiveDate, policy: &ReminderPolicy) -> bool {
    let weekday = date.weekday().num_days_from_sunday();
    !policy.weekend_days.contains(&weekday) && !policy.holidays.contains(&date)
}

fn next_business_day(mut date: NaiveDate, policy: &ReminderPolicy) -> NaiveDate {
    for _ in 0..3660 {
        if is_business_day(date, policy) {
            return date;
        }
        date += Duration::days(1);
    }
    date
}

fn workday_minutes(policy: &ReminderPolicy) -> (u32, u32) {
    let start = policy.workday_start_minute.clamp(0, 1439) as u32;
    let end = policy.workday_end_minute.clamp(0, 1440) as u32;
    if end <= start {
        (start, (start + 480).min(1440))
    } else {
        (start, end)
    }
}

fn minute_of_day(time: NaiveTime) -> u32 {
    time.hour() * 60 + time.minute()
}

fn local_datetime(zone: Tz, local: NaiveDateTime) -> Option<DateTime<Utc>> {
    match zone.from_local_datetime(&local) {
        LocalResult::Single(value) => Some(value.with_timezone(&Utc)),
        LocalResult::Ambiguous(earliest, _) => Some(earliest.with_timezone(&Utc)),
        LocalResult::None => None,
    }
}

/// Adds working-time minutes to `start` in the policy's zone, skipping
/// weekends, holidays and out-of-hours periods. This is how the unanswered
/// interval for escalation and transfer is measured.
pub fn add_business_minutes(
    start: DateTime<Utc>,
    mut minutes: i64,
    policy: &ReminderPolicy,
) -> DateTime<Utc> {
    if minutes <= 0 {
        return start;
    }
    let zone = policy.zone();
    let (start_minute, end_minute) = workday_minutes(policy);
    let mut local = start.with_timezone(&zone).naive_local();
    let mut date = local.date();
    let mut guard = 0u32;
    while guard < 4000 {
        guard += 1;
        if !is_business_day(date, policy) {
            date = next_business_day(date + Duration::days(1), policy);
            local = date.and_hms_opt(start_minute / 60, start_minute % 60, 0).unwrap_or(local);
            continue;
        }
        let open = match date.and_hms_opt(start_minute / 60, start_minute % 60, 0) {
            Some(value) => value,
            None => return start,
        };
        let close = match date.and_hms_opt(end_minute / 60, end_minute % 60, 0) {
            Some(value) => value,
            None => return start,
        };
        if local < open {
            local = open;
        }
        let now_minute = minute_of_day(local.time());
        if now_minute >= end_minute || local >= close {
            date = next_business_day(date + Duration::days(1), policy);
            local = date
                .and_hms_opt(start_minute / 60, start_minute % 60, 0)
                .unwrap_or(local);
            continue;
        }
        let available = (close - local).num_minutes();
        if minutes <= available {
            let target = local + Duration::minutes(minutes);
            return local_datetime(zone, target).unwrap_or(start);
        }
        minutes -= available;
        date = next_business_day(date + Duration::days(1), policy);
        local = date
            .and_hms_opt(start_minute / 60, start_minute % 60, 0)
            .unwrap_or(local);
    }
    start
}

/// Builds the default reminder stages for a task due at `due_date`.
///
/// The caller reconciles these with existing jobs using the unique key
/// `(task, due_revision, recipient, policy, stage)` so replays never schedule
/// a second visible notice.
pub fn plan_reminder_jobs(
    due_date: DateTime<Utc>,
    owner_id: Option<Uuid>,
    policy: &ReminderPolicy,
) -> Vec<ReminderPlanItem> {
    let mut plan = Vec::new();
    let Some(owner) = owner_id else {
        return plan;
    };
    let advance_at = due_date - Duration::minutes(policy.advance_minutes.max(0));
    let grace_at = due_date + Duration::minutes(policy.grace_minutes.max(0));
    // Zero offsets suppress the redundant stage. When both are zero an explicit
    // single-time follow-up still schedules exactly one advance notice at due.
    let single_at = policy.advance_minutes <= 0 && policy.grace_minutes <= 0;
    if single_at || policy.advance_minutes > 0 {
        plan.push(ReminderPlanItem {
            stage: ReminderStage::Advance,
            scheduled_for: advance_at,
            recipient: Some(owner),
        });
    }
    if !single_at && policy.grace_minutes > 0 {
        plan.push(ReminderPlanItem {
            stage: ReminderStage::Grace,
            scheduled_for: grace_at,
            recipient: Some(owner),
        });
    }
    let escalation_at = add_business_minutes(
        grace_at,
        policy.unanswered_business_minutes.max(0),
        policy,
    );
    if let Some(lead) = policy.escalation_lead_id {
        plan.push(ReminderPlanItem {
            stage: ReminderStage::Escalation,
            scheduled_for: escalation_at,
            recipient: Some(lead),
        });
    }
    if policy.permits_transfer() {
        plan.push(ReminderPlanItem {
            stage: ReminderStage::Redistribute,
            scheduled_for: escalation_at,
            recipient: Some(owner),
        });
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn policy() -> ReminderPolicy {
        ReminderPolicy {
            id: Uuid::new_v4(),
            branch_id: Uuid::new_v4(),
            task_id: None,
            project_id: None,
            scope: "task".to_string(),
            status: "active".to_string(),
            mode: "follow_up_only".to_string(),
            advance_minutes: 60,
            grace_minutes: 30,
            max_attempts: 3,
            retry_backoff_seconds: 300,
            timezone: "America/Sao_Paulo".to_string(),
            workday_start_minute: 540,
            workday_end_minute: 1020,
            weekend_days: vec![0, 6],
            holidays: vec![],
            escalation_lead_id: None,
            unanswered_business_minutes: 480,
            pause_at: None,
            expires_at: None,
            approved_by: None,
        }
    }

    #[test]
    fn date_only_round_trips_as_all_day_end_of_day() {
        let patch = parse_deadline_value(&json!("2026-12-31"), None, Some("America/Sao_Paulo"))
            .expect("date");
        let resolved = resolve_deadline(patch).expect("resolve");
        assert!(resolved.due_all_day);
        assert_eq!(resolved.due_timezone.as_deref(), Some("America/Sao_Paulo"));
        assert_eq!(
            resolved.due_date_only,
            NaiveDate::from_ymd_opt(2026, 12, 31)
        );
        let instant = resolved.due_date.expect("instant");
        assert_eq!(display_date(Some(instant), true, Some("America/Sao_Paulo"), resolved.due_date_only), NaiveDate::from_ymd_opt(2026, 12, 31));
    }

    #[test]
    fn business_minutes_skip_weekend_and_holiday() {
        let mut policy = policy();
        policy.holidays = vec![
            NaiveDate::from_ymd_opt(2026, 12, 21).expect("holiday"),
        ];
        let zone = policy.zone();
        let friday = zone
            .with_ymd_and_hms(2026, 12, 18, 16, 0, 0)
            .single()
            .expect("friday")
            .with_timezone(&Utc);
        let result = add_business_minutes(friday, 480, &policy);
        let local = result.with_timezone(&zone);
        // Friday contributes 60 minutes. The remaining 420 start Tuesday at 09:00.
        assert_eq!(local.date_naive(), NaiveDate::from_ymd_opt(2026, 12, 22).expect("tue"));
        assert_eq!(local.time(), friday.with_timezone(&zone).time());
    }

    #[test]
    fn default_plan_has_advance_and_grace_at_expected_instants() {
        let zone = Tz::America__Sao_Paulo;
        let due = zone
            .with_ymd_and_hms(2026, 12, 15, 17, 0, 0)
            .single()
            .expect("due")
            .with_timezone(&Utc);
        let owner = Uuid::new_v4();
        let items = plan_reminder_jobs(due, Some(owner), &policy());
        let advance = items.iter().find(|i| i.stage == ReminderStage::Advance).expect("advance");
        let grace = items.iter().find(|i| i.stage == ReminderStage::Grace).expect("grace");
        assert_eq!(advance.scheduled_for, due - Duration::minutes(60));
        assert_eq!(grace.scheduled_for, due + Duration::minutes(30));
    }

    #[test]
    fn zero_offsets_schedule_a_single_stage_at_requested_time() {
        let zone = Tz::America__Sao_Paulo;
        let due = zone
            .with_ymd_and_hms(2026, 12, 24, 12, 0, 0)
            .single()
            .expect("due")
            .with_timezone(&Utc);
        let owner = Uuid::new_v4();
        let mut policy = policy();
        policy.advance_minutes = 180;
        policy.grace_minutes = 0;
        let items = plan_reminder_jobs(due, Some(owner), &policy);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].stage, ReminderStage::Advance);
        assert_eq!(items[0].scheduled_for, due - Duration::minutes(180));
        policy.advance_minutes = 0;
        policy.grace_minutes = 120;
        let items = plan_reminder_jobs(due, Some(owner), &policy);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].stage, ReminderStage::Grace);
        assert_eq!(items[0].scheduled_for, due + Duration::minutes(120));
        policy.advance_minutes = 0;
        policy.grace_minutes = 0;
        let items = plan_reminder_jobs(due, Some(owner), &policy);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].stage, ReminderStage::Advance);
        assert_eq!(items[0].scheduled_for, due);
    }
}
