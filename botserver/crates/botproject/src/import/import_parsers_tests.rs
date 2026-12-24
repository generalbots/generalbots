//! Date and duration parsers shared by the MS Project and MPP importers.
//!
//! Both accept what the source files actually contain — `YYYY-MM-DDT00:00:00`
//! timestamps, plain dates and the two slash forms — and return `None` for
//! anything else so the caller can fall back to the project start date.
use super::*;

#[test]
fn an_ms_timestamp_keeps_its_date_and_drops_the_time() {
    assert_eq!(
        parse_ms_date("2026-09-01T00:00:00"),
        chrono::NaiveDate::from_ymd_opt(2026, 9, 1)
    );
}

#[test]
fn a_plain_iso_date_parses() {
    assert_eq!(
        parse_ms_date("2026-09-01"),
        chrono::NaiveDate::from_ymd_opt(2026, 9, 1)
    );
}

#[test]
fn an_unparsable_ms_date_yields_none() {
    assert_eq!(parse_ms_date(""), None);
    assert_eq!(parse_ms_date("01/09/2026"), None);
    assert_eq!(parse_ms_date("2026-13-45T00:00:00"), None);
}

#[test]
fn a_missing_duration_yields_none() {
    assert_eq!(parse_ms_duration_minutes(None, 8.0), None);
}

#[test]
fn a_duration_keeps_working_minutes_not_rounded_days() {
    assert_eq!(parse_ms_duration_minutes(Some("PT8H"), 8.0), Some(480.0));
    assert_eq!(parse_ms_duration_minutes(Some("PT16H"), 8.0), Some(960.0));
    assert_eq!(parse_ms_duration_minutes(Some("PT4H"), 8.0), Some(240.0));
    assert_eq!(parse_ms_duration_minutes(Some("PT4H30M"), 8.0), Some(270.0));
    assert_eq!(parse_ms_duration_minutes(Some("PT8H0M0S"), 8.0), Some(480.0));
    assert_eq!(parse_ms_duration_minutes(Some("PT0H0M0S"), 8.0), Some(0.0));
}

#[test]
fn a_day_duration_uses_the_project_hours_per_day() {
    assert_eq!(parse_ms_duration_minutes(Some("P2D"), 6.0), Some(720.0));
    assert_eq!(parse_ms_duration_minutes(Some("P2D"), 8.0), Some(960.0));
}

#[test]
fn a_malformed_time_duration_yields_none() {
    assert_eq!(parse_ms_duration_minutes(Some("5"), 8.0), None);
    assert_eq!(parse_ms_duration_minutes(Some("PTXH"), 8.0), None);
    assert_eq!(parse_ms_duration_minutes(Some("PT4X"), 8.0), None);
}

#[test]
fn a_timestamp_exposes_the_time_of_day() {
    assert_eq!(minutes_since_midnight("2026-09-01T09:30:00"), Some(570));
    assert_eq!(minutes_since_midnight("2026-09-01T00:00:00"), Some(0));
    assert_eq!(minutes_since_midnight("2026-09-01"), Some(0));
}

#[test]
fn an_offset_is_cut_before_the_civil_time_is_read() {
    assert_eq!(minutes_since_midnight("2026-09-01T09:30:00Z"), Some(570));
    assert_eq!(
        minutes_since_midnight("2026-09-01T09:30:00+03:00"),
        Some(570)
    );
    assert!(has_timezone_offset("2026-09-01T09:30:00Z"));
    assert!(has_timezone_offset("2026-09-01T09:30:00-05:00"));
    assert!(!has_timezone_offset("2026-09-01T09:30:00"));
}

#[test]
fn work_is_read_as_hours() {
    assert_eq!(parse_ms_work(&Some("PT16H".to_string()), 8.0), Some(16.0));
    assert_eq!(parse_ms_work(&Some("PT1.5H".to_string()), 8.0), Some(1.5));
    assert_eq!(parse_ms_work(&Some("P1D".to_string()), 6.0), Some(6.0));
    assert_eq!(parse_ms_work(&Some("P1D".to_string()), 8.0), Some(8.0));
    assert_eq!(parse_ms_work(&Some("P2D".to_string()), 6.0), Some(12.0));
}

#[test]
fn work_outside_the_time_form_yields_none() {
    assert_eq!(parse_ms_work(&None, 8.0), None);
    assert_eq!(parse_ms_work(&Some("5".to_string()), 8.0), None);
    assert_eq!(parse_ms_work(&Some("PTXH".to_string()), 8.0), None);
}

#[test]
fn the_flexible_parser_accepts_the_three_documented_forms() {
    assert_eq!(
        parse_date_flexible("2026-09-01"),
        chrono::NaiveDate::from_ymd_opt(2026, 9, 1)
    );
    assert_eq!(
        parse_date_flexible("09/01/2026"),
        chrono::NaiveDate::from_ymd_opt(2026, 9, 1)
    );
}

#[test]
fn a_slash_date_that_fits_both_orders_is_read_month_first() {
    // US order is tried before day-first, so "01/09/2026" is 9 January.
    assert_eq!(
        parse_date_flexible("01/09/2026"),
        chrono::NaiveDate::from_ymd_opt(2026, 1, 9)
    );
}

#[test]
fn the_flexible_parser_rejects_impossible_and_empty_dates() {
    assert_eq!(parse_date_flexible(""), None);
    assert_eq!(parse_date_flexible("13/45/2026"), None);
    assert_eq!(parse_date_flexible("not a date"), None);
}
