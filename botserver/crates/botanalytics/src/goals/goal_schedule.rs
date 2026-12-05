//! When a goal run is due (#3225).
//!
//! A run is scheduled either by a fixed interval (the #3223 behaviour) or by a
//! five-field cron expression evaluated in a named time zone. Cron is
//! **DST-safe** by construction: the expression matches *local wall clock*
//! minutes, and each match is resolved against the zone. A spring-forward gap
//! has no wall time (the minute is skipped), and a fall-back overlap is claimed
//! once (the first occurrence) because the next fire is always computed
//! strictly after the cursor — see [`CronExpr::next_fire`].
//!
//! Everything here is dependency-free except `chrono`/`chrono-tz`, so the
//! parser, the local-time rules and the DST boundary are covered by executed
//! tests (`goal_schedule_tests.rs`).

use std::str::FromStr;

use chrono::{DateTime, Datelike, Duration, LocalResult, NaiveDateTime, TimeZone, Timelike, Utc};
use chrono_tz::Tz;

use super::run_policy::{clamp_interval, MAX_INTERVAL_SECS};

/// Longest accepted cron expression (characters).
pub const MAX_CRON_CHARS: usize = 120;
/// How far ahead/behind the expression is searched. A valid expression that
/// matches nothing inside a year (e.g. `0 0 30 2 *`) is refused.
pub const MAX_SEARCH_MINUTES: i64 = 366 * 24 * 60;

/// Time zone used when a run does not name one.
pub const DEFAULT_TIMEZONE: &str = "UTC";

/// How a run produces checkpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduleMode {
    Interval,
    Cron,
}

impl ScheduleMode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Interval => "interval",
            Self::Cron => "cron",
        }
    }

    /// Strict parser for API input. `None` means the label is unknown — the
    /// caller returns a typed error instead of silently falling back.
    #[must_use]
    pub fn parse_label(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "interval" => Some(Self::Interval),
            "cron" => Some(Self::Cron),
            _ => None,
        }
    }

    /// Lenient parser for a stored row: an unknown label is read as interval,
    /// which cannot fabricate progress on its own.
    #[must_use]
    pub fn from_label(raw: &str) -> Self {
        Self::parse_label(raw).unwrap_or(Self::Interval)
    }
}

/// Why a cron expression or its time zone is unusable. Every variant maps to a
/// machine code the API returns; the human message is localized.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CronError {
    Empty,
    TooLong,
    /// `n` fields instead of five.
    FieldCount(usize),
    /// Field `position` (1-based) is malformed; `value` is echoed for logs.
    Field {
        position: usize,
        value: String,
    },
    /// Syntactically valid but no match inside [`MAX_SEARCH_MINUTES`].
    NoOccurrence,
    /// The time zone name is not an IANA identifier known to chrono-tz.
    Timezone,
}

impl CronError {
    /// Machine code (`cron_empty`, `cron_no_occurrence`, …).
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Empty => "cron_empty",
            Self::TooLong => "cron_too_long",
            Self::FieldCount(_) => "cron_field_count",
            Self::Field { .. } => "cron_field_invalid",
            Self::NoOccurrence => "cron_no_occurrence",
            Self::Timezone => "timezone_invalid",
        }
    }

    #[must_use]
    pub fn is_timezone(&self) -> bool {
        matches!(self, Self::Timezone)
    }
}

/// A parsed five-field cron expression: minute hour day-of-month month
/// day-of-week. Sunday is `0` (or `7`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CronExpr {
    minutes: Field,
    hours: Field,
    days: Field,
    months: Field,
    weekdays: Field,
    /// `true` when the source field was `*`, which changes the day rule
    /// (`day` and `weekday` are OR-ed only when both are restricted).
    day_any: bool,
    weekday_any: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Field {
    bits: u64,
}

impl Field {
    fn contains(&self, value: u32) -> bool {
        value < 64 && (self.bits >> value) & 1 == 1
    }
}

/// Parses a five-field expression. Seconds and years are not accepted.
pub fn parse_cron(raw: &str) -> Result<CronExpr, CronError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CronError::Empty);
    }
    if trimmed.chars().count() > MAX_CRON_CHARS {
        return Err(CronError::TooLong);
    }
    let fields: Vec<&str> = trimmed.split_whitespace().collect();
    if fields.len() != 5 {
        return Err(CronError::FieldCount(fields.len()));
    }
    let minutes = parse_field(fields[0], 0, 59, 1)?;
    let hours = parse_field(fields[1], 0, 23, 2)?;
    let days = parse_field(fields[2], 1, 31, 3)?;
    let months = parse_field(fields[3], 1, 12, 4)?;
    let weekdays = parse_weekdays(fields[4])?;
    Ok(CronExpr {
        minutes,
        hours,
        days,
        months,
        weekdays,
        day_any: fields[2].trim() == "*",
        weekday_any: fields[4].trim() == "*",
    })
}

/// Resolves an IANA zone name (`America/New_York`). Empty means UTC.
pub fn parse_timezone(raw: &str) -> Result<Tz, CronError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Tz::UTC);
    }
    Tz::from_str(trimmed).map_err(|_| CronError::Timezone)
}

impl CronExpr {
    /// True when `local` (a wall-clock minute in the schedule's zone) matches.
    fn matches(&self, local: &NaiveDateTime) -> bool {
        if !self.minutes.contains(local.minute())
            || !self.hours.contains(local.hour())
            || !self.months.contains(local.month())
        {
            return false;
        }
        let day = self.days.contains(local.day());
        let weekday = self
            .weekdays
            .contains(local.weekday().num_days_from_sunday());
        if self.day_any || self.weekday_any {
            day && weekday
        } else {
            day || weekday
        }
    }

    /// First occurrence strictly after `after`, evaluated in `tz`.
    ///
    /// - spring forward (gap): the missing wall time never matches, so the
    ///   next existing minute fires;
    /// - fall back (overlap): the wall time exists twice and the earlier
    ///   instant is returned; a second call after that instant moves on to the
    ///   next day because the search starts at the following minute.
    #[must_use]
    pub fn next_fire(&self, tz: Tz, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let start_local = after
            .with_timezone(&tz)
            .naive_local()
            .with_second(0)
            .and_then(|local| local.with_nanosecond(0))?;
        for step in 1..=MAX_SEARCH_MINUTES {
            let local = start_local + Duration::minutes(step);
            if !self.matches(&local) {
                continue;
            }
            match tz.from_local_datetime(&local) {
                LocalResult::Single(dt) => {
                    let dt = dt.with_timezone(&Utc);
                    if dt > after {
                        return Some(dt);
                    }
                }
                LocalResult::Ambiguous(first, second) => {
                    let dt = first.with_timezone(&Utc).min(second.with_timezone(&Utc));
                    if dt > after {
                        return Some(dt);
                    }
                }
                // The wall time does not exist (DST gap); it never fires.
                LocalResult::None => {}
            }
        }
        None
    }

    /// True when the expression fires at least once inside a year.
    #[must_use]
    pub fn fires_within_a_year(&self, tz: Tz, after: DateTime<Utc>) -> bool {
        self.next_fire(tz, after).is_some()
    }
}

/// A parsed schedule: the interval or the cron expression plus its zone.
#[derive(Debug, Clone)]
pub enum Cadence {
    Interval(u64),
    Cron { expr: CronExpr, tz: Tz },
}

impl Cadence {
    /// Builds a cadence from stored columns. `cron` is required for cron mode.
    pub fn new(
        mode: ScheduleMode,
        interval_seconds: u64,
        cron: Option<&str>,
        timezone: Option<&str>,
    ) -> Result<Self, CronError> {
        match mode {
            ScheduleMode::Interval => Ok(Self::Interval(clamp_interval(interval_seconds))),
            ScheduleMode::Cron => {
                let raw = cron.ok_or(CronError::Empty)?;
                let expr = parse_cron(raw)?;
                let tz = parse_timezone(timezone.unwrap_or(DEFAULT_TIMEZONE))?;
                Ok(Self::Cron { expr, tz })
            }
        }
    }

    /// Sleep before the next poll. For cron this is the exact distance to the
    /// next occurrence (no cap: a yearly schedule simply sleeps a year).
    #[must_use]
    pub fn delay_seconds(&self, now: DateTime<Utc>) -> u64 {
        match self {
            Self::Interval(seconds) => clamp_interval(*seconds).max(1),
            Self::Cron { expr, tz } => match expr.next_fire(*tz, now) {
                Some(next) => {
                    let delta = (next - now).num_seconds();
                    u64::try_from(delta.max(1)).unwrap_or(MAX_INTERVAL_SECS)
                }
                None => MAX_INTERVAL_SECS,
            },
        }
    }

    /// Most recent occurrence at or before `now`, searching strictly after
    /// `floor`.
    ///
    /// A tick runs the **latest** due occurrence, not the oldest unprocessed
    /// one: after downtime the schedule resumes at the occurrence due now
    /// instead of replaying a backlog in a burst. Two ticks inside the same
    /// occurrence resolve to the same slot, so the second one is a duplicate
    /// and never writes a second checkpoint.
    #[must_use]
    pub fn latest_due(&self, now: DateTime<Utc>, floor: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let Self::Cron { expr, tz } = self else {
            return None;
        };
        let mut cursor = floor;
        let mut latest = None;
        // Bounded so a very old cursor cannot turn one tick into an unbounded
        // scan; `next_fire` itself is already bounded by `MAX_SEARCH_MINUTES`.
        for _ in 0..MAX_SEARCH_MINUTES {
            let next = expr.next_fire(*tz, cursor)?;
            if next > now {
                break;
            }
            latest = Some(next);
            cursor = next;
        }
        latest
    }

    /// Slot a tick would claim, or `None` when there is nothing new to run.
    /// `Err`-free: an unusable schedule is rejected when the run is loaded.
    #[must_use]
    pub fn due_slot(
        &self,
        now: DateTime<Utc>,
        last_slot: Option<i64>,
        created_at: DateTime<Utc>,
    ) -> Option<i64> {
        match self {
            Self::Interval(seconds) => Some(super::run_policy::slot_for(now.timestamp(), *seconds)),
            Self::Cron { .. } => {
                let floor = last_slot
                    .and_then(|slot| DateTime::<Utc>::from_timestamp(slot, 0))
                    .unwrap_or(created_at);
                let latest = self.latest_due(now, floor)?;
                if Some(latest.timestamp()) == last_slot {
                    return None;
                }
                Some(latest.timestamp())
            }
        }
    }
}

fn parse_weekdays(raw: &str) -> Result<Field, CronError> {
    let mut field = parse_field(raw, 0, 7, 5)?;
    // `7` is the documented alias for Sunday.
    if field.contains(7) {
        field.bits |= 1;
        field.bits &= !(1 << 7);
    }
    Ok(field)
}

fn parse_field(raw: &str, min: u32, max: u32, position: usize) -> Result<Field, CronError> {
    let mut bits = 0u64;
    for token in raw.split(',') {
        let token = token.trim();
        if token.is_empty() {
            return Err(field_error(position, raw));
        }
        let (range, step) = match token.split_once('/') {
            Some((range, step)) => {
                let step = step
                    .parse::<u32>()
                    .map_err(|_| field_error(position, raw))?;
                if step == 0 {
                    return Err(field_error(position, raw));
                }
                (range, step)
            }
            None => (token, 1),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((start, end)) = range.split_once('-') {
            (
                parse_number(start, position, raw)?,
                parse_number(end, position, raw)?,
            )
        } else {
            let start = parse_number(range, position, raw)?;
            if step == 1 {
                (start, start)
            } else {
                (start, max)
            }
        };
        if start < min || end > max || start > end {
            return Err(field_error(position, raw));
        }
        let mut value = start;
        while value <= end {
            if value < 64 {
                bits |= 1u64 << value;
            }
            value += step;
        }
    }
    Ok(Field { bits })
}

fn parse_number(raw: &str, position: usize, source: &str) -> Result<u32, CronError> {
    raw.trim()
        .parse::<u32>()
        .map_err(|_| field_error(position, source))
}

fn field_error(position: usize, value: &str) -> CronError {
    CronError::Field {
        position,
        value: value.to_string(),
    }
}
