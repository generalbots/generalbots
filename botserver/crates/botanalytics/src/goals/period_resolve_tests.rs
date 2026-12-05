//! Executed tests for the shared period resolver (#3250): the `current` alias,
//! the narrowest-period rule, rolling re-derivation and preset compatibility.

use chrono::{DateTime, NaiveDate, Utc};

use super::{PeriodResolver, CURRENT_PERIOD_ALIAS};
use super::period_store::PeriodRow;
use super::super::period_rule;
use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    match NaiveDate::from_ymd_opt(year, month, day) {
        Some(value) => value,
        None => panic!("test date {year}-{month}-{day} must be valid"),
    }
}

fn now() -> DateTime<Utc> {
    match DateTime::parse_from_rfc3339("2026-08-15T12:00:00Z") {
        Ok(value) => value.with_timezone(&Utc),
        Err(error) => panic!("bad test clock: {error}"),
    }
}

fn row(
    key: &str,
    source: &str,
    rule: Option<&str>,
    start: NaiveDate,
    end: NaiveDate,
    timezone: &str,
) -> PeriodRow {
    PeriodRow {
        period_key: key.to_string(),
        label: key.to_string(),
        source: source.to_string(),
        rule: rule.map(str::to_string),
        start_date: start,
        end_date: end,
        timezone: timezone.to_string(),
    }
}

#[test]
fn a_custom_period_covering_today_is_the_current_period() {
    let rows = vec![row(
        "aug-nov-2026",
        "custom",
        None,
        date(2026, 8, 15),
        date(2026, 11, 30),
        "UTC",
    )];
    let resolver = PeriodResolver::from_rows(rows, now(), "UTC");
    assert_eq!(resolver.current().key, "aug-nov-2026");
    assert_eq!(
        resolver.resolve(CURRENT_PERIOD_ALIAS).map(|w| w.key),
        Some("aug-nov-2026".to_string())
    );
    assert!(resolver.current().is_current);
    assert_eq!(resolver.current().next_start_date, date(2026, 12, 1));
}

#[test]
fn the_narrowest_covering_custom_period_wins() {
    let rows = vec![
        row(
            "annual-2026",
            "custom",
            None,
            date(2026, 1, 1),
            date(2026, 12, 31),
            "UTC",
        ),
        row(
            "q3-2026",
            "custom",
            None,
            date(2026, 7, 1),
            date(2026, 9, 30),
            "UTC",
        ),
    ];
    let resolver = PeriodResolver::from_rows(rows, now(), "UTC");
    assert_eq!(resolver.current().key, "q3-2026");
}

#[test]
fn a_rolling_row_is_re_derived_at_read_time() {
    // The stored snapshot is stale on purpose: a read must recompute the window.
    let rows = vec![row(
        "rolling:quarter",
        "rolling",
        Some("rolling:quarter"),
        date(2026, 1, 1),
        date(2026, 3, 31),
        "UTC",
    )];
    let resolver = PeriodResolver::from_rows(rows, now(), "UTC");
    let current = resolver.current();
    assert_eq!(current.key, "rolling:quarter");
    assert_eq!(current.start_date, date(2026, 7, 1));
    assert_eq!(current.end_date, date(2026, 9, 30));
    assert_eq!(current.next_start_date, date(2026, 10, 1));
    assert_eq!(current.source, PeriodSource::Rolling);

    let trailing = match resolver.resolve("rolling:days:90") {
        Some(window) => window,
        None => panic!("an unregistered rolling spec must still resolve"),
    };
    assert_eq!(trailing.end_date, date(2026, 8, 15));
    assert_eq!(period_rule::span_days(trailing.start_date, trailing.end_date), 90);
    assert_eq!(trailing.key, "rolling:days:90");
}

#[test]
fn without_a_registry_the_current_period_is_the_preset_quarter() {
    let resolver = PeriodResolver::from_rows(Vec::new(), now(), "UTC");
    let current = resolver.current();
    assert_eq!(current.key, "q3-2026");
    assert_eq!(current.source, PeriodSource::Preset);
    assert_eq!(current.start_date, date(2026, 7, 1));
    assert_eq!(current.end_date, date(2026, 9, 30));
    assert_eq!(current.next_start_date, date(2026, 10, 1));
    assert_eq!(current.next_end_date, date(2026, 12, 31));
}

#[test]
fn presets_resolve_with_the_legacy_spelling_and_canonicalize() {
    let resolver = PeriodResolver::from_rows(Vec::new(), now(), "UTC");
    let q2 = match resolver.resolve("Q2 2026") {
        Some(window) => window,
        None => panic!("Q2 2026 must resolve"),
    };
    assert_eq!(q2.key, "q2-2026");
    assert_eq!(q2.start_date, date(2026, 4, 1));
    assert_eq!(q2.end_date, date(2026, 6, 30));
    assert!(!q2.is_current);
    assert_eq!(
        resolver.resolve_key("Q2 2026"),
        Some("q2-2026".to_string())
    );
    assert!(resolver.resolve("fiscal-2026").is_none());
    assert!(resolver.resolve("").is_none());
}

#[test]
fn a_registered_key_is_matched_case_insensitively() {
    let rows = vec![row(
        "aug-nov-2026",
        "custom",
        None,
        date(2026, 8, 15),
        date(2026, 11, 30),
        "UTC",
    )];
    let resolver = PeriodResolver::from_rows(rows, now(), "UTC");
    assert_eq!(
        resolver.resolve_key("AUG-NOV-2026"),
        Some("aug-nov-2026".to_string())
    );
}

#[test]
fn the_list_puts_the_current_window_first_without_duplicating_it() {
    let resolver = PeriodResolver::from_rows(Vec::new(), now(), "UTC");
    let list = resolver.list();
    assert_eq!(list.current, "q3-2026");
    assert_eq!(list.periods.len(), 1);
    assert_eq!(list.periods[0].key, "q3-2026");

    let rows = vec![row(
        "q3-2026",
        "custom",
        None,
        date(2026, 7, 1),
        date(2026, 9, 30),
        "UTC",
    )];
    let resolver = PeriodResolver::from_rows(rows, now(), "UTC");
    let list = resolver.list();
    assert_eq!(list.periods.len(), 1);
    assert_eq!(list.periods[0].source, PeriodSource::Custom);
}

#[test]
fn a_corrupt_rolling_rule_falls_back_to_the_stored_snapshot() {
    let rows = vec![row(
        "rolling:custom",
        "rolling",
        Some("rolling:fortnight"),
        date(2026, 8, 1),
        date(2026, 8, 31),
        "UTC",
    )];
    let resolver = PeriodResolver::from_rows(rows, now(), "UTC");
    let resolved = match resolver.resolve("rolling:custom") {
        Some(window) => window,
        None => panic!("the stored row must still be readable"),
    };
    assert_eq!(resolved.start_date, date(2026, 8, 1));
    assert_eq!(resolved.end_date, date(2026, 8, 31));
}

#[test]
fn today_is_resolved_in_the_period_zone() {
    // 2026-08-15T12:00Z is still 2026-08-15 in Sao Paulo (UTC-3).
    let rows = vec![row(
        "aug-nov-2026",
        "custom",
        None,
        date(2026, 8, 15),
        date(2026, 11, 30),
        "America/Sao_Paulo",
    )];
    let resolver = PeriodResolver::from_rows(rows, now(), "America/Sao_Paulo");
    assert!(resolver.current().is_current);
    // A late-UTC instant is already the next day in Tokyo but not in UTC.
    let late = match DateTime::parse_from_rfc3339("2026-08-15T23:30:00Z") {
        Ok(value) => value.with_timezone(&Utc),
        Err(error) => panic!("bad test clock: {error}"),
    };
    assert_eq!(
        period_rule::resolve_today(late, "Asia/Tokyo"),
        Ok(date(2026, 8, 16))
    );
    assert_eq!(
        period_rule::resolve_today(late, "UTC"),
        Ok(date(2026, 8, 15))
    );
}
