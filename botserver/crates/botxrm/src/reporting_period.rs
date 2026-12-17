//! #4407 — shared calendar-month boundary for XRM "Won This Month" readers.
//!
//! Both the HTML summary card (`/api/xrm/stats/won-month`) and the JSON
//! aggregate (`/api/xrm/stats`) must ask the same question: which won deals
//! closed during the current calendar month in the branch's reporting time
//! zone, up to the current instant? The old code used `Utc::now() - 31 days`,
//! which leaked the previous month's closes into the first morning of a new
//! month and treated every month as 31 days long.
//!
//! The reporting zone is the existing provider-workspace setting for the
//! branch, otherwise the signed-in user's saved profile timezone. When no
//! usable zone is configured the established UTC fallback applies. The local
//! first-of-month midnight is converted once to UTC, which is the database
//! time basis for `xrm_deals.closed_at`.

use axum::http::HeaderMap;
use chrono::{DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Utc};
use chrono_tz::Tz;
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

const FALLBACK_TIMEZONE: &str = "UTC";

#[derive(Debug, Clone, Copy)]
enum ResolvedZone {
    Iana(Tz),
    Fixed(i32),
}

fn parse_numeric_offset(value: &str) -> Option<i32> {
    let trimmed = value.trim();
    let mut body = trimmed;
    for prefix in ["UTC", "GMT", "utc", "gmt"] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            body = rest.trim();
            break;
        }
    }
    if body.is_empty() {
        return Some(0);
    }
    let negative = match body.chars().next() {
        Some('-') => true,
        Some('+') => false,
        _ => return None,
    };
    let digits = body.get(1..)?;
    let (hours, minutes) = match digits.split_once(':') {
        Some((hours, minutes)) => (hours, minutes),
        None if digits.len() > 2 => (digits.get(..2)?, digits.get(2..)?),
        None => (digits, "0"),
    };
    let hours: i32 = hours.parse().ok()?;
    let minutes: i32 = minutes.parse().ok()?;
    if hours > 14 || minutes > 59 {
        return None;
    }
    let total = hours * 60 + minutes;
    Some(if negative { -total } else { total })
}

fn resolve_zone(timezone: &str) -> ResolvedZone {
    let value = timezone.trim();
    if value.is_empty() || value.eq_ignore_ascii_case("utc") || value.eq_ignore_ascii_case("gmt") {
        return ResolvedZone::Iana(Tz::UTC);
    }
    match value.parse::<Tz>() {
        Ok(tz) => ResolvedZone::Iana(tz),
        Err(_) => match parse_numeric_offset(value) {
            Some(offset) => ResolvedZone::Fixed(offset),
            None => {
                log::warn!("XRM reporting timezone {value:?} is invalid, falling back to UTC");
                ResolvedZone::Iana(Tz::UTC)
            }
        },
    }
}

/// Converts local midnight for the first day of a month to UTC. A daylight
/// saving gap at midnight moves the first instant to the first valid local
/// minute of that day; an ambiguous midnight keeps the earlier occurrence.
fn local_midnight_utc(zone: Tz, naive: NaiveDateTime) -> Option<DateTime<Utc>> {
    match zone.from_local_datetime(&naive) {
        LocalResult::Single(value) => Some(value.with_timezone(&Utc)),
        LocalResult::Ambiguous(earliest, _) => Some(earliest.with_timezone(&Utc)),
        LocalResult::None => {
            for minutes in 1..=(24 * 60) {
                let candidate = naive.checked_add_signed(Duration::minutes(minutes))?;
                match zone.from_local_datetime(&candidate) {
                    LocalResult::Single(value) => return Some(value.with_timezone(&Utc)),
                    LocalResult::Ambiguous(earliest, _) => {
                        return Some(earliest.with_timezone(&Utc));
                    }
                    LocalResult::None => continue,
                }
            }
            None
        }
    }
}

fn month_start_naive(now: DateTime<Utc>) -> Option<NaiveDateTime> {
    let date = NaiveDate::from_ymd_opt(now.year(), now.month(), 1)?;
    date.and_hms_opt(0, 0, 0)
}

/// The first instant of the current calendar month in `timezone`, expressed in
/// UTC (the database time basis).
pub fn month_start_utc(now: DateTime<Utc>, timezone: &str) -> DateTime<Utc> {
    match resolve_zone(timezone) {
        ResolvedZone::Iana(zone) => {
            let local = now.with_timezone(&zone);
            let naive = match NaiveDate::from_ymd_opt(local.year(), local.month(), 1)
                .and_then(|date| date.and_hms_opt(0, 0, 0))
            {
                Some(value) => value,
                None => return now,
            };
            local_midnight_utc(zone, naive).unwrap_or(now)
        }
        ResolvedZone::Fixed(offset_minutes) => {
            let shifted = now + Duration::minutes(i64::from(offset_minutes));
            let naive = match month_start_naive(shifted) {
                Some(value) => value,
                None => return now,
            };
            Utc.from_utc_datetime(&(naive - Duration::minutes(i64::from(offset_minutes))))
        }
    }
}

#[derive(QueryableByName)]
struct TextRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    value: Option<String>,
}

fn branch_reporting_timezone(conn: &mut PgConnection, branch_id: Uuid) -> Option<String> {
    let result = diesel::sql_query(
        "SELECT timezone::text AS value \
           FROM provider_workspace_settings \
          WHERE operating_branch_id = $1 \
            AND timezone IS NOT NULL \
            AND btrim(timezone) <> '' \
          ORDER BY updated_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .get_result::<TextRow>(conn)
    .optional();
    match result {
        Ok(row) => row.and_then(|row| row.value),
        Err(error) => {
            log::warn!("XRM branch reporting timezone lookup failed: {error}");
            None
        }
    }
}

fn caller_reporting_timezone(conn: &mut PgConnection, headers: &HeaderMap) -> Option<String> {
    let email = crate::scope::email_from_jwt(headers)
        .or_else(|| crate::scope::email_from_session(headers))?
        .trim()
        .to_ascii_lowercase();
    if email.is_empty() {
        return None;
    }
    let result = diesel::sql_query(
        "SELECT up.preference_value #>> '{}' AS value \
           FROM user_preferences up \
           JOIN users u ON u.id = up.user_id \
          WHERE lower(u.email) = $1 AND up.preference_key = 'timezone' \
          LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(&email)
    .get_result::<TextRow>(conn)
    .optional();
    match result {
        Ok(row) => row
            .and_then(|row| row.value)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty()),
        Err(error) => {
            log::warn!("XRM caller reporting timezone lookup failed: {error}");
            None
        }
    }
}

/// The branch's existing reporting timezone, falling back to the caller's
/// saved profile timezone and finally to UTC when none is configured.
pub fn reporting_timezone(
    conn: &mut PgConnection,
    branch_id: Uuid,
    headers: &HeaderMap,
) -> String {
    branch_reporting_timezone(conn, branch_id)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| caller_reporting_timezone(conn, headers))
        .unwrap_or_else(|| FALLBACK_TIMEZONE.to_string())
}

/// Shared month-to-date bounds `[start, now]` for both Won This Month readers.
pub fn month_to_date_bounds(
    conn: &mut PgConnection,
    branch_id: Uuid,
    headers: &HeaderMap,
    now: DateTime<Utc>,
) -> (DateTime<Utc>, DateTime<Utc>) {
    let timezone = reporting_timezone(conn, branch_id, headers);
    (month_start_utc(now, &timezone), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(raw: &str) -> DateTime<Utc> {
        match DateTime::parse_from_rfc3339(raw) {
            Ok(parsed) => parsed.with_timezone(&Utc),
            Err(_) => DateTime::<Utc>::MIN_UTC,
        }
    }

    #[test]
    fn month_start_uses_the_calendar_month_not_thirty_one_days() {
        let march = at("2026-03-01T12:00:00Z");
        assert_eq!(month_start_utc(march, "UTC"), at("2026-03-01T00:00:00Z"));
        let december = at("2026-12-31T23:00:00Z");
        assert_eq!(
            month_start_utc(december, "UTC"),
            at("2026-12-01T00:00:00Z")
        );
        let january = at("2027-01-01T00:30:00Z");
        assert_eq!(month_start_utc(january, "UTC"), at("2027-01-01T00:00:00Z"));
    }

    #[test]
    fn leap_february_and_adjacent_months_have_their_own_start() {
        let leap = at("2028-02-15T12:00:00Z");
        assert_eq!(
            month_start_utc(leap, "UTC"),
            at("2028-02-01T00:00:00Z")
        );
        assert_eq!(
            month_start_utc(at("2028-03-01T00:00:00Z"), "UTC"),
            at("2028-03-01T00:00:00Z")
        );
        assert_eq!(
            month_start_utc(at("2028-01-31T23:59:59Z"), "UTC"),
            at("2028-01-01T00:00:00Z")
        );
    }

    #[test]
    fn non_utc_reporting_zone_uses_its_local_midnight() {
        // March 1 noon in Sao Paulo is 15:00 UTC; local midnight was 03:00 UTC.
        let noon = at("2026-03-01T15:00:00Z");
        assert_eq!(
            month_start_utc(noon, "America/Sao_Paulo"),
            at("2026-03-01T03:00:00Z")
        );
        // 2026-03-01T02:59:59Z is still February 28 in Sao Paulo and belongs
        // to the previous month's start (2026-02-01T03:00:00Z).
        let before_local_march = at("2026-03-01T02:59:59Z");
        assert_eq!(
            month_start_utc(before_local_march, "America/Sao_Paulo"),
            at("2026-02-01T03:00:00Z")
        );
        // Auckland is ahead of UTC: Jan 1 local starts Dec 31 UTC.
        assert_eq!(
            month_start_utc(at("2027-01-01T00:30:00Z"), "Pacific/Auckland"),
            at("2026-12-31T11:00:00Z")
        );
    }

    #[test]
    fn reporting_zone_handles_daylight_saving_offsets() {
        assert_eq!(
            month_start_utc(at("2026-03-15T12:00:00Z"), "America/New_York"),
            at("2026-03-01T05:00:00Z")
        );
        assert_eq!(
            month_start_utc(at("2026-04-15T12:00:00Z"), "America/New_York"),
            at("2026-04-01T04:00:00Z")
        );
    }

    #[test]
    fn numeric_offsets_and_invalid_zones_fall_back_predictably() {
        assert_eq!(
            month_start_utc(at("2026-03-01T12:00:00Z"), "UTC-3"),
            at("2026-03-01T03:00:00Z")
        );
        assert_eq!(
            month_start_utc(at("2026-03-01T12:00:00Z"), "not-a-zone"),
            at("2026-03-01T00:00:00Z")
        );
        assert_eq!(
            month_start_utc(at("2026-03-01T12:00:00Z"), ""),
            at("2026-03-01T00:00:00Z")
        );
    }
}
