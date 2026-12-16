//! #4222 — offline tests of the follow-up verification contract.

use chrono::{TimeZone, Utc};
use super::*;

fn at(day: u32, hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, day, hour, 0, 0)
        .single()
        .unwrap_or_default()
}

fn reading(id: u128, value: f64, source: &str, day: u32, hour: u32) -> FollowUpReading {
    FollowUpReading {
        id: Uuid::from_u128(id),
        value,
        source: source.to_string(),
        created_at: at(day, hour),
    }
}

#[test]
fn completing_a_task_alone_does_not_verify_impact() {
    let readings = vec![reading(1, 45.0, "auto", 10, 9)];
    let result = verify_impact(Some(at(10, 10)), 30.0, "decrease", &readings);
    assert!(!result.verified);
    assert_eq!(result.status, "pending_reading");
}

#[test]
fn old_reading_before_completion_does_not_verify() {
    let readings = vec![reading(1, 30.0, "auto", 10, 9)];
    let result = verify_impact(Some(at(10, 10)), 30.0, "decrease", &readings);
    assert!(!result.verified);
    assert_eq!(result.status, "pending_reading");
}

#[test]
fn manual_reading_after_completion_is_not_trusted() {
    let readings = vec![reading(1, 30.0, "manual", 11, 9)];
    let result = verify_impact(Some(at(10, 10)), 30.0, "decrease", &readings);
    assert!(!result.verified);
    assert_eq!(result.status, "pending_reading");
}

#[test]
fn trusted_reading_of_thirty_after_completion_verifies() {
    let readings = vec![
        reading(1, 45.0, "auto", 10, 9),
        reading(2, 30.0, "auto", 11, 9),
    ];
    let result = verify_impact(Some(at(10, 10)), 30.0, "decrease", &readings);
    assert!(result.verified);
    assert_eq!(result.status, "verified");
    assert_eq!(result.observed_value, Some(30.0));
    assert_eq!(result.verified_at, Some(at(11, 9)));
}

#[test]
fn trusted_reading_that_misses_expected_value_is_not_verified() {
    let readings = vec![reading(1, 40.0, "auto", 11, 9)];
    let result = verify_impact(Some(at(10, 10)), 30.0, "decrease", &readings);
    assert!(!result.verified);
    assert_eq!(result.status, "not_verified");
}

#[test]
fn expected_value_and_direction_are_stable() {
    assert_eq!(expected_direction(0.0, 100.0), "increase");
    assert_eq!(expected_direction(100.0, 30.0), "decrease");
    assert_eq!(resolve_expected_value(30.0, 45.0, None), Ok(30.0));
    assert!(resolve_expected_value(30.0, 45.0, Some(f64::NAN)).is_err());
    assert!(is_trusted_source("review"));
    assert!(!is_trusted_source("manual"));
}
