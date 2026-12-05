//! Rolling windows and calendar successors (#3250).
//!
//! Every function here is pure: a [`PeriodRule`], a calendar date and (for the
//! timezone helpers) a `DateTime<Utc>`. That is what makes the rolling window
//! deterministic for a fixed date and lets the DST boundary be covered by an
//! executed test.
//!
//! DST is safe by construction. A window is a pair of `NaiveDate` values and
//! all arithmetic happens on the calendar (`add_days`, `add_months`), never on
//! instants. The IANA zone only decides *which calendar day* "today" is, so a
//! spring-forward or fall-back day cannot move a `2026-08-15` bound.

use chrono::{Datelike, Days, NaiveDate};
use chrono_tz::Tz;
use std::str::FromStr;

use super::*;

/// Prefix of a rolling spec (`rolling:quarter`, `rolling:weeks:13`).
pub const ROLLING_PREFIX: &str = "rolling:";
/// Zone used when neither the period nor the caller names one.
pub const DEFAULT_PERIOD_TIMEZONE: &str = "UTC";

/// Longest span a rolling rule may cover, in days. Keeps a `days:N` rule from
/// describing a "window" that is a decade wide.
pub const MAX_ROLLING_DAYS: u16 = 366;
/// Longest rolling span in weeks (two years).
pub const MAX_ROLLING_WEEKS: u16 = 104;

/// A rolling cadence. Calendar rules align to the month/quarter/year boundary;
/// `Days`/`Weeks` are trailing windows that end today (inclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PeriodRule {
    Month,
    Quarter,
    Year,
    Days(u16),
    Weeks(u16),
}

impl PeriodRule {
    /// Strict parser for the canonical spec (`rolling:month`, `rolling:days:90`).
    /// An unknown spec is a typed 422 instead of a silently empty window.
    pub fn parse(raw: &str) -> Result<Self, GoalsError> {
        let spec = raw.trim().to_ascii_lowercase();
        let body = spec
            .strip_prefix(ROLLING_PREFIX)
            .ok_or_else(|| invalid_period("rule_invalid", "rule"))?;
        match body {
            "month" => Ok(Self::Month),
            "quarter" => Ok(Self::Quarter),
            "year" => Ok(Self::Year),
            other => {
                let (unit, count) = other
                    .split_once(':')
                    .ok_or_else(|| invalid_period("rule_invalid", "rule"))?;
                let count: u16 = count
                    .parse()
                    .map_err(|_| invalid_period("rule_invalid", "rule"))?;
                match unit {
                    "days" if (1..=MAX_ROLLING_DAYS).contains(&count) => Ok(Self::Days(count)),
                    "weeks" if (1..=MAX_ROLLING_WEEKS).contains(&count) => Ok(Self::Weeks(count)),
                    _ => Err(invalid_period("rule_invalid", "rule")),
                }
            }
        }
    }

    /// Canonical registry key (also what an objective stores as its period).
    #[must_use]
    pub fn canonical_key(self) -> String {
        match self {
            Self::Month => format!("{ROLLING_PREFIX}month"),
            Self::Quarter => format!("{ROLLING_PREFIX}quarter"),
            Self::Year => format!("{ROLLING_PREFIX}year"),
            Self::Days(days) => format!("{ROLLING_PREFIX}days:{days}"),
            Self::Weeks(weeks) => format!("{ROLLING_PREFIX}weeks:{weeks}"),
        }
    }

    /// The live window for `today` (inclusive on both ends).
    #[must_use]
    pub fn window(self, today: NaiveDate) -> (NaiveDate, NaiveDate) {
        match self {
            Self::Month => month_window(today),
            Self::Quarter => quarter_window(today),
            Self::Year => (
                NaiveDate::from_ymd_opt(today.year(), 1, 1).unwrap_or(today),
                NaiveDate::from_ymd_opt(today.year(), 12, 31).unwrap_or(today),
            ),
            Self::Days(days) => (shift(today, 1 - i64::from(days)), today),
            Self::Weeks(weeks) => (shift(today, 1 - i64::from(weeks) * 7), today),
        }
    }

    /// The window that follows `window`. A trailing window advances one day
    /// (tomorrow's window overlaps today's); a calendar window advances one
    /// whole unit.
    #[must_use]
    pub fn following_window(self, window: (NaiveDate, NaiveDate)) -> (NaiveDate, NaiveDate) {
        let (start, end) = window;
        match self {
            Self::Days(_) | Self::Weeks(_) => (shift(start, 1), shift(end, 1)),
            Self::Month => month_window(shift(end, 1)),
            Self::Quarter => quarter_window(shift(end, 1)),
            Self::Year => {
                let next = end.year().saturating_add(1);
                (
                    NaiveDate::from_ymd_opt(next, 1, 1).unwrap_or(end),
                    NaiveDate::from_ymd_opt(next, 12, 31).unwrap_or(end),
                )
            }
        }
    }

    /// The first whole unit after `source_end`, used by a rollover that derives
    /// its target (`next_rule`). Trailing rules start the day after the source
    /// ends and keep their length.
    #[must_use]
    pub fn successor_window(self, source_end: NaiveDate) -> (NaiveDate, NaiveDate) {
        let next = shift(source_end, 1);
        match self {
            Self::Days(days) => (next, shift(next, i64::from(days) - 1)),
            Self::Weeks(weeks) => (next, shift(next, i64::from(weeks) * 7 - 1)),
            Self::Month | Self::Quarter | Self::Year => {
                let aligned = self.window(next);
                if aligned.0 == next {
                    aligned
                } else {
                    self.following_window(aligned)
                }
            }
        }
    }

    /// Human-free label fallback for the API (the UI localizes its own).
    #[must_use]
    pub fn default_label(self) -> String {
        self.canonical_key()
    }
}

/// First and last day of the month containing `day`.
#[must_use]
pub fn month_window(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let first = NaiveDate::from_ymd_opt(day.year(), day.month(), 1).unwrap_or(day);
    (first, last_day_of_month(first))
}

/// First and last day of the quarter containing `day`.
#[must_use]
pub fn quarter_window(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let first_month = ((day.month() - 1) / 3) * 3 + 1;
    let first = NaiveDate::from_ymd_opt(day.year(), first_month, 1).unwrap_or(day);
    let end_month = first_month + 2;
    let end = NaiveDate::from_ymd_opt(day.year(), end_month, 1).unwrap_or(first);
    (first, last_day_of_month(end))
}

fn last_day_of_month(day: NaiveDate) -> NaiveDate {
    let (year, month) = if day.month() == 12 {
        (day.year().saturating_add(1), 1)
    } else {
        (day.year(), day.month() + 1)
    };
    let first_next = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(day);
    shift(first_next, -1)
}

/// Calendar-day shift. Out-of-range dates clamp to `day` instead of panicking.
#[must_use]
pub fn shift(day: NaiveDate, days: i64) -> NaiveDate {
    let magnitude = days.unsigned_abs();
    let moved = if days >= 0 {
        day.checked_add_days(Days::new(magnitude))
    } else {
        day.checked_sub_days(Days::new(magnitude))
    };
    moved.unwrap_or(day)
}

/// Inclusive span length in days.
#[must_use]
pub fn span_days(start: NaiveDate, end: NaiveDate) -> i64 {
    end.signed_duration_since(start).num_days().saturating_add(1)
}

/// The window that follows an arbitrary custom range: the same span starting
/// the day after it ends.
#[must_use]
pub fn custom_following(start: NaiveDate, end: NaiveDate) -> (NaiveDate, NaiveDate) {
    let length = span_days(start, end);
    let next_start = shift(end, 1);
    (next_start, shift(next_start, length - 1))
}

/// A canonical timezone name, or the typed `timezone_invalid` refusal.
pub fn validate_timezone(raw: &str) -> Result<String, GoalsError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(DEFAULT_PERIOD_TIMEZONE.to_string());
    }
    Tz::from_str(trimmed)
        .map(|zone| zone.name().to_string())
        .map_err(|_| invalid_period("timezone_invalid", "timezone"))
}

/// Today's calendar date in `timezone`. An invalid zone is typed, never a
/// silent UTC fallback.
pub fn resolve_today(now: DateTime<Utc>, timezone: &str) -> Result<NaiveDate, GoalsError> {
    let zone = if timezone.trim().is_empty() {
        Tz::UTC
    } else {
        Tz::from_str(timezone.trim()).map_err(|_| invalid_period("timezone_invalid", "timezone"))?
    };
    Ok(now.with_timezone(&zone).date_naive())
}

/// The built-in presets as a window, reusing the importer's canonical spelling
/// (`q2-2026`, `annual-2026`). Returns the canonical key with the bounds.
#[must_use]
pub fn preset_window(raw: &str) -> Option<(String, NaiveDate, NaiveDate)> {
    let canonical = super::import_parse::normalise_period(raw).ok()?;
    let (start, end) = super::import_parse::period_bounds(&canonical)?;
    Some((canonical, start, end))
}

/// The preset that follows a canonical preset key (`q4-2026` → `q1-2027`).
#[must_use]
pub fn next_preset(raw: &str) -> Option<(String, NaiveDate, NaiveDate)> {
    let canonical = super::import_parse::normalise_period(raw).ok()?;
    let (unit, year) = canonical.split_once('-')?;
    let year: i32 = year.parse().ok()?;
    let next_key = match unit {
        "q1" => format!("q2-{year}"),
        "q2" => format!("q3-{year}"),
        "q3" => format!("q4-{year}"),
        "q4" => format!("q1-{}", year.saturating_add(1)),
        "h1" => format!("h2-{year}"),
        "h2" => format!("h1-{}", year.saturating_add(1)),
        "annual" => format!("annual-{}", year.saturating_add(1)),
        _ => return None,
    };
    preset_window(&next_key)
}

/// Typed field refusal used across the period modules.
#[must_use]
pub fn invalid_period(code: &'static str, field: &'static str) -> GoalsError {
    GoalsError::InvalidPeriod { code, field }
}

#[cfg(test)]
#[path = "period_rule_tests.rs"]
mod period_rule_tests;
