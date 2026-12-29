//! Unit tests for the shared scheduled-report time rules (#4841).

use super::*;
use chrono::TimeZone;

fn policy(
    frequency: &str,
    time: &str,
    timezone: &str,
    day_of_week: Option<i32>,
    day_of_month: Option<i32>,
) -> ReportScheduleTimePolicy {
    ReportScheduleTimePolicy::new(frequency, time, day_of_week, day_of_month, timezone)
}

#[test]
fn daily_next_occurrence_uses_the_named_timezone() {
    // 2026-06-27 08:30 UTC is 05:30 in America/Sao_Paulo (-03).
    let now = Utc
        .with_ymd_and_hms(2026, 6, 27, 8, 30, 0)
        .single()
        .expect("timestamp");
    let preview = preview_report_occurrence(
        &policy("daily", "09:00", "America/Sao_Paulo", None, None),
        now.timestamp_millis(),
    )
    .expect("next run");
    // 09:00 -03 == 12:00 UTC on the same day.
    assert_eq!(preview.next_ms, 1_782_561_600_000);
    assert_eq!(preview.next_local, "2026-06-27T09:00:00");
    assert_eq!(preview.timezone, "America/Sao_Paulo");
    assert!(!preview.skipped);
    assert!(!preview.repeated);
}

#[test]
fn spring_forward_skipped_time_follows_the_skip_policy() {
    // 2026-03-08 02:30 does not exist in America/New_York (02:00 -> 03:00).
    let now = Utc
        .with_ymd_and_hms(2026, 3, 8, 6, 0, 0)
        .single()
        .expect("timestamp");
    let mut skip = policy("daily", "02:30", "America/New_York", None, None);
    skip.skipped_policy = "skip".to_string();
    let skipped = preview_report_occurrence(&skip, now.timestamp_millis()).expect("next");
    assert_eq!(skipped.next_local, "2026-03-09T02:30:00");
    assert!(!skipped.skipped);

    let mut shift = policy("daily", "02:30", "America/New_York", None, None);
    shift.skipped_policy = "next".to_string();
    let shifted = preview_report_occurrence(&shift, now.timestamp_millis()).expect("gap shift");
    assert!(shifted.skipped);
    // The first valid instant after the gap is 03:00 EDT (07:00 UTC).
    assert_eq!(shifted.next_local, "2026-03-08T03:00:00");
}

#[test]
fn fall_back_repeated_time_runs_once_by_policy() {
    // 2026-11-01 01:30 occurs twice in America/New_York: 05:30 UTC (EDT) and
    // 06:30 UTC (EST). Advance from just before the first occurrence.
    let now = Utc
        .with_ymd_and_hms(2026, 11, 1, 4, 0, 0)
        .single()
        .expect("timestamp");
    let mut first = policy("daily", "01:30", "America/New_York", None, None);
    first.repeated_policy = "first".to_string();
    let a = preview_report_occurrence(&first, now.timestamp_millis()).expect("first");
    assert!(a.repeated);
    assert_eq!(a.next_ms, 1_793_511_000_000);
    // Strictly after the first occurrence, the daily run moves to the next day
    // instead of firing the repeated wall time a second time.
    let next = preview_report_occurrence(&first, a.next_ms).expect("next day");
    assert_eq!(next.next_local, "2026-11-02T01:30:00");

    let mut second = policy("daily", "01:30", "America/New_York", None, None);
    second.repeated_policy = "second".to_string();
    let b = preview_report_occurrence(&second, now.timestamp_millis()).expect("second");
    assert!(b.repeated);
    assert_eq!(b.next_ms, 1_793_514_600_000);
}

#[test]
fn weekly_and_monthly_policies_match_their_day() {
    let now = Utc
        .with_ymd_and_hms(2026, 6, 27, 12, 0, 0)
        .single()
        .expect("timestamp");
    // 2026-06-27 is a Saturday; next Monday is 2026-06-29.
    let weekly = preview_report_occurrence(
        &policy("weekly", "09:00", "UTC", Some(1), None),
        now.timestamp_millis(),
    )
    .expect("weekly");
    assert_eq!(weekly.next_local, "2026-06-29T09:00:00");
    let monthly = preview_report_occurrence(
        &policy("monthly", "09:00", "UTC", None, Some(5)),
        now.timestamp_millis(),
    )
    .expect("monthly");
    assert_eq!(monthly.next_local, "2026-07-05T09:00:00");
}

#[test]
fn invalid_policies_are_refused_with_stable_codes() {
    assert_eq!(
        validate_report_time_policy(&policy("hourly", "09:00", "UTC", None, None)),
        Err("invalid-frequency".to_string())
    );
    assert_eq!(
        validate_report_time_policy(&policy("daily", "25:00", "UTC", None, None)),
        Err("invalid-time".to_string())
    );
    assert_eq!(
        validate_report_time_policy(&policy("daily", "09:00", "Mars/Base", None, None)),
        Err("invalid-timezone".to_string())
    );
}

#[test]
fn text_protocol_round_trips_and_matches_native_preview() {
    let now = Utc
        .with_ymd_and_hms(2026, 6, 27, 8, 30, 0)
        .single()
        .expect("timestamp");
    let policy = policy("daily", "09:00", "America/Sao_Paulo", None, None);
    let encoded = encode_request(&policy, now.timestamp_millis()).expect("encode");
    let decoded = decode_request(&encoded).expect("decode");
    let native = preview_report_occurrence(&decoded.policy, decoded.now_ms).expect("native");
    let text = super::super::report_schedule_codec::preview_report_occurrence_text(&encoded)
        .expect("text");
    assert!(text.contains("STATUS\tok"));
    assert!(text.contains(&format!("NEXT_MS\t{}", native.next_ms)));
    assert!(text.contains("NEXT_LOCAL\t2026-06-27T09:00:00"));
}

#[test]
fn recipients_are_validated_and_deduplicated() {
    let normalized = normalize_report_recipients(&[
        "Team@Example.com".to_string(),
        "team@example.com".to_string(),
        "manager@example.com".to_string(),
    ])
    .expect("recipients");
    assert_eq!(normalized, vec!["Team@Example.com", "manager@example.com"]);
    assert_eq!(
        normalize_report_recipients(&["not-an-email".to_string()]),
        Err("invalid-recipients".to_string())
    );
}
