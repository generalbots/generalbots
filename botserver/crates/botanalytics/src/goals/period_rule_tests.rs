//! Executed tests for rolling windows, presets and the calendar successors
//! (#3250). Pure functions only, so the DST boundary is exercised without a
//! database or a wall clock.

use chrono::{DateTime, NaiveDate, Utc};

use super::{
    custom_following, next_preset, preset_window, quarter_window, resolve_today, shift, span_days,
    validate_timezone, PeriodRule,
};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    match NaiveDate::from_ymd_opt(year, month, day) {
        Some(value) => value,
        None => panic!("test date {year}-{month}-{day} must be valid"),
    }
}

fn at(rfc3339: &str) -> DateTime<Utc> {
    match DateTime::parse_from_rfc3339(rfc3339) {
        Ok(value) => value.with_timezone(&Utc),
        Err(error) => panic!("bad test clock {rfc3339}: {error}"),
    }
}

fn rule(raw: &str) -> PeriodRule {
    match PeriodRule::parse(raw) {
        Ok(rule) => rule,
        Err(error) => panic!("{raw} must parse: {error}"),
    }
}

#[test]
fn a_rolling_spec_parses_to_its_canonical_key() {
    let cases = [
        ("rolling:month", PeriodRule::Month, "rolling:month"),
        (" Rolling:Quarter ", PeriodRule::Quarter, "rolling:quarter"),
        ("rolling:year", PeriodRule::Year, "rolling:year"),
        ("rolling:days:90", PeriodRule::Days(90), "rolling:days:90"),
        ("rolling:weeks:13", PeriodRule::Weeks(13), "rolling:weeks:13"),
    ];
    for (raw, expected, key) in cases {
        assert_eq!(rule(raw), expected, "{raw} must parse");
        assert_eq!(expected.canonical_key(), key);
    }
}

#[test]
fn an_unknown_or_out_of_range_rolling_spec_is_refused() {
    for raw in [
        "month",
        "rolling:",
        "rolling:fortnight",
        "rolling:days:0",
        "rolling:days:367",
        "rolling:weeks:0",
        "rolling:weeks:105",
        "rolling:days:many",
        "rolling:other:3",
    ] {
        assert!(PeriodRule::parse(raw).is_err(), "{raw} must be refused");
    }
}

#[test]
fn a_calendar_rule_snaps_to_the_containing_unit() {
    let day = date(2026, 8, 15);
    assert_eq!(rule("rolling:month").window(day), (date(2026, 8, 1), date(2026, 8, 31)));
    assert_eq!(
        rule("rolling:quarter").window(day),
        (date(2026, 7, 1), date(2026, 9, 30))
    );
    assert_eq!(
        rule("rolling:year").window(day),
        (date(2026, 1, 1), date(2026, 12, 31))
    );
    // A leap February and a December edge both resolve.
    assert_eq!(
        quarter_window(date(2028, 12, 31)),
        (date(2028, 10, 1), date(2028, 12, 31))
    );
}

#[test]
fn a_trailing_window_ends_today_and_keeps_its_length() {
    let day = date(2026, 8, 15);
    let (start, end) = rule("rolling:days:90").window(day);
    assert_eq!(end, day);
    assert_eq!(span_days(start, end), 90);
    let (start, end) = rule("rolling:weeks:13").window(day);
    assert_eq!(end, day);
    assert_eq!(span_days(start, end), 13 * 7);
    assert_eq!(rule("rolling:days:1").window(day), (day, day));
}

#[test]
fn the_following_window_is_deterministic() {
    let q3 = (date(2026, 7, 1), date(2026, 9, 30));
    assert_eq!(
        rule("rolling:quarter").following_window(q3),
        (date(2026, 10, 1), date(2026, 12, 31))
    );
    // A trailing window advances one day, not one length.
    let window = rule("rolling:days:90").window(date(2026, 8, 15));
    assert_eq!(
        rule("rolling:days:90").following_window(window),
        (shift(window.0, 1), date(2026, 8, 16))
    );
    // The next calendar unit starts the day after a unit that ended on its last
    // day, and skips the partial one otherwise.
    assert_eq!(
        rule("rolling:quarter").successor_window(date(2026, 9, 30)),
        (date(2026, 10, 1), date(2026, 12, 31))
    );
    assert_eq!(
        rule("rolling:quarter").successor_window(date(2026, 9, 15)),
        (date(2026, 10, 1), date(2026, 12, 31))
    );
    assert_eq!(
        rule("rolling:month").successor_window(date(2026, 1, 31)),
        (date(2026, 2, 1), date(2026, 2, 28))
    );
}

#[test]
fn presets_keep_the_legacy_spelling_and_succeed_across_a_year() {
    let (key, start, end) = match preset_window("Q2 2026") {
        Some(value) => value,
        None => panic!("Q2 2026 must resolve"),
    };
    assert_eq!(key, "q2-2026");
    assert_eq!((start, end), (date(2026, 4, 1), date(2026, 6, 30)));

    let (key, start, end) = match next_preset("q4-2026") {
        Some(value) => value,
        None => panic!("q4-2026 must have a successor"),
    };
    assert_eq!(key, "q1-2027");
    assert_eq!((start, end), (date(2027, 1, 1), date(2027, 3, 31)));

    let (key, _, _) = match next_preset("annual-2026") {
        Some(value) => value,
        None => panic!("annual-2026 must have a successor"),
    };
    assert_eq!(key, "annual-2027");
    assert!(preset_window("fiscal-2026").is_none());
}

#[test]
fn a_custom_range_is_followed_by_its_own_length() {
    let start = date(2026, 8, 15);
    let end = date(2026, 11, 30);
    let (next_start, next_end) = custom_following(start, end);
    assert_eq!(next_start, date(2026, 12, 1));
    assert_eq!(span_days(next_start, next_end), span_days(start, end));
    assert_eq!(next_end, shift(next_start, span_days(start, end) - 1));
}

#[test]
fn today_in_a_zone_is_the_local_calendar_day_across_both_dst_edges() {
    // 2026-03-08 is the US spring-forward day (02:00 → 03:00 in New York).
    assert_eq!(
        resolve_today(at("2026-03-08T06:30:00Z"), "America/New_York"),
        Ok(date(2026, 3, 8))
    );
    assert_eq!(
        resolve_today(at("2026-03-08T07:30:00Z"), "America/New_York"),
        Ok(date(2026, 3, 8))
    );
    // 2026-11-01 is the fall-back day (02:00 → 01:00).
    assert_eq!(
        resolve_today(at("2026-11-01T05:30:00Z"), "America/New_York"),
        Ok(date(2026, 11, 1))
    );
    assert_eq!(
        resolve_today(at("2026-11-01T06:30:00Z"), "America/New_York"),
        Ok(date(2026, 11, 1))
    );
    // UTC and an empty zone agree.
    assert_eq!(
        resolve_today(at("2026-03-08T23:59:00Z"), ""),
        Ok(date(2026, 3, 8))
    );
}

#[test]
fn a_dst_day_never_moves_a_calendar_window_bound() {
    let today = match resolve_today(at("2026-03-08T07:30:00Z"), "America/New_York") {
        Ok(day) => day,
        Err(error) => panic!("today must resolve: {error}"),
    };
    let (start, end) = rule("rolling:quarter").window(today);
    assert_eq!((start, end), (date(2026, 1, 1), date(2026, 3, 31)));
    let (start, end) = rule("rolling:days:30").window(today);
    assert_eq!(end, date(2026, 3, 8));
    assert_eq!(span_days(start, end), 30);
}

#[test]
fn a_timezone_name_is_canonicalized_and_an_unknown_one_refused() {
    assert_eq!(validate_timezone(" UTC "), Ok("UTC".to_string()));
    assert_eq!(
        validate_timezone("Europe/Berlin"),
        Ok("Europe/Berlin".to_string())
    );
    assert!(validate_timezone("Mars/Olympus").is_err());
    // A named-but-fixed offset is not an IANA zone either.
    assert!(validate_timezone("+02:00").is_err());
}
