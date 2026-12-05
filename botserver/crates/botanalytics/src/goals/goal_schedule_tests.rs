//! Executed tests for cron scheduling and DST handling (#3225).

use chrono::{DateTime, Utc};

use super::goal_schedule::{
    parse_cron, parse_timezone, Cadence, CronError, ScheduleMode, DEFAULT_TIMEZONE,
};
use super::run_policy::{slot_for, MAX_INTERVAL_SECS};

fn at(rfc3339: &str) -> DateTime<Utc> {
    match DateTime::parse_from_rfc3339(rfc3339) {
        Ok(value) => value.with_timezone(&Utc),
        Err(error) => panic!("bad test clock {rfc3339}: {error}"),
    }
}

fn new_york() -> chrono_tz::Tz {
    match parse_timezone("America/New_York") {
        Ok(tz) => tz,
        Err(error) => panic!("America/New_York must resolve: {error:?}"),
    }
}

#[test]
fn a_five_field_expression_accepts_stars_ranges_lists_and_steps() {
    for raw in [
        "* * * * *",
        "*/5 * * * *",
        "0 9 * * 1-5",
        "10-20/5 * * * *",
        "0,30 8,18 * * 0,7",
        " 0 0 1 * * ",
    ] {
        assert!(parse_cron(raw).is_ok(), "{raw} must parse");
    }
    assert_eq!(parse_cron(""), Err(CronError::Empty));
    assert_eq!(parse_cron("   "), Err(CronError::Empty));
}

#[test]
fn the_expression_must_have_exactly_five_fields() {
    assert_eq!(parse_cron("0 0 * *"), Err(CronError::FieldCount(4)));
    assert_eq!(parse_cron("0 0 0 * * *"), Err(CronError::FieldCount(6)));
}

#[test]
fn out_of_range_or_malformed_fields_are_refused() {
    assert!(matches!(
        parse_cron("60 * * * *"),
        Err(CronError::Field { position: 1, .. })
    ));
    assert!(matches!(
        parse_cron("* 24 * * *"),
        Err(CronError::Field { position: 2, .. })
    ));
    assert!(matches!(
        parse_cron("0 0 32 * *"),
        Err(CronError::Field { position: 3, .. })
    ));
    assert!(matches!(
        parse_cron("0 0 * 13 *"),
        Err(CronError::Field { position: 4, .. })
    ));
    assert!(matches!(
        parse_cron("0 0 * * 8"),
        Err(CronError::Field { position: 5, .. })
    ));
    for raw in ["*/0 * * * *", "5-1 * * * *", "abc * * * *", "1,,2 * * * *"] {
        assert!(parse_cron(raw).is_err(), "{raw} must be refused");
    }
    assert_eq!(
        parse_cron(&"*".repeat(200)),
        Err(CronError::TooLong)
    );
}

#[test]
fn a_sunday_may_be_written_as_zero_or_seven() {
    let tz = chrono_tz::UTC;
    let sunday = parse_cron("0 0 * * 7");
    let zero = parse_cron("0 0 * * 0");
    let after = at("2026-12-05T12:00:00Z"); // Saturday
    let from_seven = sunday.map(|expr| expr.next_fire(tz, after)).ok().flatten();
    let from_zero = zero.map(|expr| expr.next_fire(tz, after)).ok().flatten();
    assert_eq!(from_seven, Some(at("2026-12-06T00:00:00Z")));
    assert_eq!(from_seven, from_zero);
}

#[test]
fn steps_lists_and_ranges_fire_only_on_their_minute() {
    let expr = match parse_cron("10-20/5 8 * * *") {
        Ok(expr) => expr,
        Err(error) => panic!("expression must parse: {error:?}"),
    };
    assert_eq!(
        expr.next_fire(chrono_tz::UTC, at("2026-12-05T07:00:00Z")),
        Some(at("2026-12-05T08:10:00Z"))
    );
    assert_eq!(
        expr.next_fire(chrono_tz::UTC, at("2026-12-05T08:10:00Z")),
        Some(at("2026-12-05T08:15:00Z"))
    );
    // 08:20 is the last match; the next one is tomorrow morning.
    assert_eq!(
        expr.next_fire(chrono_tz::UTC, at("2026-12-05T08:20:00Z")),
        Some(at("2026-12-06T08:10:00Z"))
    );
}

#[test]
fn a_date_that_never_exists_is_refused() {
    let expr = match parse_cron("0 0 30 2 *") {
        Ok(expr) => expr,
        Err(error) => panic!("syntax is valid: {error:?}"),
    };
    assert!(!expr.fires_within_a_year(chrono_tz::UTC, at("2026-12-05T00:00:00Z")));
    assert_eq!(expr.next_fire(chrono_tz::UTC, at("2026-12-05T00:00:00Z")), None);
}

#[test]
fn time_zones_are_iana_names_with_utc_as_the_default() {
    assert_eq!(parse_timezone("").map(|tz| tz.name()), Ok(DEFAULT_TIMEZONE));
    assert_eq!(
        parse_timezone(" America/New_York ").map(|tz| tz.name()),
        Ok("America/New_York")
    );
    assert_eq!(parse_timezone("Mars/Base"), Err(CronError::Timezone));
    assert_eq!(parse_timezone("../etc/passwd"), Err(CronError::Timezone));
}

#[test]
fn spring_forward_skips_the_missing_wall_time() {
    // 2026-03-08 02:00 EST jumps to 03:00 EDT: 02:30 does not exist.
    let expr = match parse_cron("30 2 * * *") {
        Ok(expr) => expr,
        Err(error) => panic!("expression must parse: {error:?}"),
    };
    let tz = new_york();
    assert_eq!(
        expr.next_fire(tz, at("2026-03-07T00:00:00Z")),
        Some(at("2026-03-07T07:30:00Z"))
    );
    // The gap day is skipped; the next fire is the following local 02:30 EDT.
    assert_eq!(
        expr.next_fire(tz, at("2026-03-08T05:00:00Z")),
        Some(at("2026-03-09T06:30:00Z"))
    );
}

#[test]
fn fall_back_fires_once_on_the_first_overlap() {
    // 2026-11-01 01:30 exists twice: 05:30Z (EDT) and 06:30Z (EST).
    let expr = match parse_cron("30 1 * * *") {
        Ok(expr) => expr,
        Err(error) => panic!("expression must parse: {error:?}"),
    };
    let tz = new_york();
    assert_eq!(
        expr.next_fire(tz, at("2026-11-01T04:00:00Z")),
        Some(at("2026-11-01T05:30:00Z"))
    );
    assert_eq!(
        expr.next_fire(tz, at("2026-11-01T05:30:00Z")),
        Some(at("2026-11-02T06:30:00Z")),
        "the repeated hour must not fire a second time"
    );
}

#[test]
fn a_cadence_requires_an_expression_for_cron_and_reports_its_delay() {
    assert_eq!(
        Cadence::new(ScheduleMode::Cron, 60, None, None).map(|_| ()),
        Err(CronError::Empty)
    );
    let interval = match Cadence::new(ScheduleMode::Interval, 60, Some("0 0 * * *"), None) {
        Ok(cadence) => cadence,
        Err(error) => panic!("interval ignores cron: {error:?}"),
    };
    assert_eq!(interval.delay_seconds(at("2026-12-05T00:00:00Z")), 60);

    let every_minute = match Cadence::new(ScheduleMode::Cron, 60, Some("* * * * *"), Some("UTC")) {
        Ok(cadence) => cadence,
        Err(error) => panic!("cron must parse: {error:?}"),
    };
    assert_eq!(
        every_minute.delay_seconds(at("2026-12-05T12:00:30Z")),
        30
    );
    assert_eq!(every_minute.delay_seconds(at("2026-12-05T12:00:59Z")), 1);
    assert!(every_minute.delay_seconds(at("2026-12-05T12:00:00Z")) <= MAX_INTERVAL_SECS);
}

#[test]
fn a_cron_run_is_due_only_after_its_created_at() {
    let cadence = match Cadence::new(ScheduleMode::Cron, 60, Some("* * * * *"), None) {
        Ok(cadence) => cadence,
        Err(error) => panic!("cron must parse: {error:?}"),
    };
    let created = at("2026-12-05T12:00:00Z");
    assert_eq!(
        cadence.due_slot(at("2026-12-05T12:00:30Z"), None, created),
        None
    );
    let due = cadence.due_slot(at("2026-12-05T12:01:05Z"), None, created);
    assert_eq!(due, Some(at("2026-12-05T12:01:00Z").timestamp()));
    assert_eq!(
        cadence.due_slot(at("2026-12-05T12:01:30Z"), due, created),
        None
    );
    assert_eq!(
        cadence.due_slot(at("2026-12-05T12:02:10Z"), due, created),
        Some(at("2026-12-05T12:02:00Z").timestamp())
    );
}

#[test]
fn an_interval_slot_matches_the_checkpoint_rule() {
    let cadence = match Cadence::new(ScheduleMode::Interval, 60, None, None) {
        Ok(cadence) => cadence,
        Err(error) => panic!("interval cadence must build: {error:?}"),
    };
    let now = at("2026-12-05T12:03:30Z");
    assert_eq!(
        cadence.due_slot(now, None, now),
        Some(slot_for(now.timestamp(), 60))
    );
    assert_eq!(ScheduleMode::parse_label("CRON"), Some(ScheduleMode::Cron));
    assert_eq!(ScheduleMode::parse_label("crontab"), None);
    assert_eq!(ScheduleMode::from_label("unknown"), ScheduleMode::Interval);
}
