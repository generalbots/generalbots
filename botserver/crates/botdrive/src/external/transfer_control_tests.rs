//! Unit tests for the one-way bridge job controls (#3145).
//!
//! The scheduler and the cron parser are pure, so they run without a database
//! or a provider. The DB transitions are exercised by the HTTP UAT once a
//! deployment has a bound workspace.

use super::*;
use chrono::{Datelike, TimeZone, Utc};

fn at(value: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(value)
        .expect("RFC3339")
        .with_timezone(&Utc)
}

#[test]
fn cron_fires_on_the_next_matching_minute() {
    let schedule = Schedule::parse("*/15 * * * *").expect("valid cron");
    let next = schedule
        .next_after(at("2026-12-10T10:07:30Z"))
        .expect("next");
    assert_eq!(next, at("2026-12-10T10:15:00Z"));
}

#[test]
fn cron_matches_a_fixed_hour_and_minute_once_a_day() {
    let schedule = Schedule::parse("30 2 * * *").expect("valid cron");
    let next = schedule
        .next_after(at("2026-12-10T03:00:00Z"))
        .expect("next");
    assert_eq!(next, at("2026-12-11T02:30:00Z"));
}

#[test]
fn cron_weekday_sunday_is_both_zero_and_seven() {
    let sunday_zero = Schedule::parse("0 9 * * 0").expect("valid cron");
    let sunday_seven = Schedule::parse("0 9 * * 7").expect("valid cron");
    let from = at("2026-12-10T00:00:00Z"); // Thursday
    assert_eq!(sunday_zero.next_after(from), sunday_seven.next_after(from));
    let next = sunday_zero.next_after(from).expect("next");
    assert_eq!(next.weekday().num_days_from_sunday(), 0);
}

#[test]
fn cron_accepts_lists_and_ranges() {
    let schedule = Schedule::parse("0,30 8-10 * * 1-5").expect("valid cron");
    let next = schedule
        .next_after(at("2026-12-10T10:31:00Z"))
        .expect("next");
    // Thursday 10:31 -> Friday 08:00.
    assert_eq!(next, at("2026-12-11T08:00:00Z"));
}

#[test]
fn cron_rejects_malformed_or_out_of_range_fields() {
    assert!(Schedule::parse("* * * *").is_err());
    assert!(Schedule::parse("60 * * * *").is_err());
    assert!(Schedule::parse("*/0 * * * *").is_err());
    assert!(Schedule::parse("0 0 0 * *").is_err());
}

#[test]
fn once_never_fires_again_after_its_instant() {
    let schedule = Schedule::parse("once:2026-12-10T12:00:00Z").expect("valid once");
    assert_eq!(
        schedule.next_after(at("2026-12-10T11:00:00Z")),
        Some(at("2026-12-10T12:00:00Z"))
    );
    assert_eq!(schedule.next_after(at("2026-12-10T12:00:00Z")), None);
    assert!(schedule.is_one_shot());
}

#[test]
fn interval_is_bounded_and_counts_from_now() {
    let schedule = Schedule::parse("every:30").expect("valid interval");
    assert_eq!(
        schedule.next_after(at("2026-12-10T12:00:00Z")),
        Some(at("2026-12-10T12:30:00Z"))
    );
    assert!(Schedule::parse("every:4").is_err());
    assert!(Schedule::parse("every:1441").is_err());
}

#[test]
fn next_run_returns_none_for_an_exhausted_once() {
    assert_eq!(
        next_run("once:2020-01-01T00:00:00Z", Utc::now()).expect("parsed"),
        None
    );
}

#[test]
fn a_cron_expression_can_be_prefixed_with_cron() {
    let plain = Schedule::parse("0 * * * *").expect("plain");
    let prefixed = Schedule::parse("cron: 0 * * * *").expect("prefixed");
    assert_eq!(plain, prefixed);
}

#[test]
fn cron_month_fields_are_honoured() {
    let schedule = Schedule::parse("0 0 1 2 *").expect("valid cron");
    let next = schedule
        .next_after(at("2026-12-10T00:00:00Z"))
        .expect("next");
    assert_eq!(next, at("2027-02-01T00:00:00Z"));
}

#[test]
fn local_midnight_helpers_are_stable() {
    let midnight = Utc.with_ymd_and_hms(2026, 12, 10, 0, 0, 0).unwrap();
    let schedule = Schedule::parse("0 0 * * *").expect("valid cron");
    assert_eq!(
        schedule.next_after(midnight),
        Some(at("2026-12-11T00:00:00Z"))
    );
}
