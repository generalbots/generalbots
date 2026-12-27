//! Offline unit tests for the minutes form parsers (#2068).
//!
//! Meeting forms split the start into a `date` field and a `time` field, while
//! the calendar widget sometimes posts a single RFC 3339 timestamp. `parse_dt`
//! accepts the timestamp form and returns `None` for everything else, so the
//! handler falls back to "now".
//!
//! Both shapes are normalized to UTC: the form's naive date + time pair is
//! parsed with `NaiveDateTime::parse_from_str(..).and_utc()`, while a full
//! RFC 3339 timestamp keeps its explicit offset.

use super::{default_priority, parse_dt};
use chrono::{Datelike, TimeZone, Timelike, Utc};

#[test]
fn a_full_rfc3339_date_is_accepted_in_the_date_field() {
    // Some clients post the whole timestamp in `date` and leave `time` empty;
    // the fallback branch parses it as an absolute instant.
    let parsed = parse_dt("2026-03-04T05:06:07Z", "").expect("fallback parse");
    assert_eq!(parsed, Utc.with_ymd_and_hms(2026, 3, 4, 5, 6, 7).unwrap());
}

#[test]
fn the_rfc3339_offset_is_normalised_to_utc() {
    let parsed = parse_dt("2026-03-04T05:06:07-03:00", "").expect("fallback parse");
    assert_eq!(parsed, Utc.with_ymd_and_hms(2026, 3, 4, 8, 6, 7).unwrap());
    assert_eq!(parsed.hour(), 8);
    assert_eq!(parsed.minute(), 6);
    assert_eq!(parsed.second(), 7);
}

#[test]
fn a_date_without_a_time_defaults_to_midnight_utc() {
    assert_eq!(
        parse_dt("2026-01-02", ""),
        Some(Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap())
    );
}

#[test]
fn form_date_and_time_are_combined_in_utc() {
    assert_eq!(
        parse_dt("2026-01-02", "09:30"),
        Some(Utc.with_ymd_and_hms(2026, 1, 2, 9, 30, 0).unwrap())
    );
    assert_eq!(
        parse_dt("2026-12-31", "00:00"),
        Some(Utc.with_ymd_and_hms(2026, 12, 31, 0, 0, 0).unwrap())
    );
    assert_eq!(
        parse_dt("2026-01-02", "09:30:15"),
        Some(Utc.with_ymd_and_hms(2026, 1, 2, 9, 30, 15).unwrap())
    );
}

#[test]
fn malformed_dates_and_times_are_rejected() {
    for (date, time) in [
        ("", ""),
        ("nonsense", "09:30"),
        ("2026-13-02", "09:30"),
        ("02/01/2026", "09:30"),
        ("2026-03-04T05:06:07", ""),
    ] {
        assert_eq!(
            parse_dt(date, time),
            None,
            "{date:?} + {time:?} must not parse"
        );
    }
}

#[test]
fn the_parsed_instant_keeps_its_calendar_fields() {
    let parsed = parse_dt("2026-03-04T05:06:07Z", "").expect("fallback parse");
    assert_eq!(parsed.year(), 2026);
    assert_eq!(parsed.month(), 3);
    assert_eq!(parsed.day(), 4);
}

#[test]
fn the_default_priority_is_medium() {
    assert_eq!(default_priority(), "medium");
}
