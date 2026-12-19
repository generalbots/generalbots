//! #4222 — offline tests of the follow-up verification contract.

use chrono::{NaiveDate, TimeZone, Utc};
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
    assert_eq!(resolve_expected_value(30.0, 45.0, Some(35.0)), Ok(35.0));
    assert!(resolve_expected_value(30.0, 45.0, Some(f64::NAN)).is_err());
    assert!(resolve_expected_value(30.0, 45.0, Some(45.0)).is_err(),
        "baseline value is not a measurable improvement");
    assert!(resolve_expected_value(30.0, 45.0, Some(60.0)).is_err(),
        "value on the wrong side of baseline is rejected");
    assert!(resolve_expected_value(0.0, 0.0, Some(1.0)).is_err());
    assert!(is_trusted_source("review"));
    assert!(is_trusted_source("review_correction"));
    assert!(!is_trusted_source("manual"));
    assert!(!is_trusted_source("demo"));
    assert!(!is_trusted_source("review_reversal"));
}

#[test]
fn unknown_direction_and_non_finite_readings_never_verify() {
    let readings = vec![
        reading(1, f64::NAN, "auto", 11, 9),
        reading(2, 30.0, "auto", 11, 10),
    ];
    let unknown = verify_impact(Some(at(10, 10)), 30.0, "sideways", &readings);
    assert!(!unknown.verified);
    assert_eq!(unknown.status, "not_verified");

    let no_finite = vec![reading(1, f64::INFINITY, "auto", 11, 9)];
    let result = verify_impact(Some(at(10, 10)), 30.0, "increase", &no_finite);
    assert!(!result.verified);
    assert_eq!(result.status, "pending_reading");
}

#[test]
fn idempotency_and_task_ids_are_deterministic() {
    let org = Uuid::from_u128(1);
    let branch = Uuid::from_u128(2);
    let kr = Uuid::from_u128(3);
    let assignee = Uuid::from_u128(4);
    let due = NaiveDate::from_ymd_opt(2026, 12, 20);
    let first = fallback_idempotency_key(kr, assignee, 30.0, due, "Reduce", Some("to 30"));
    let second = fallback_idempotency_key(kr, assignee, 30.0, due, "Reduce", Some("to 30"));
    assert_eq!(first, second);
    assert_eq!(resolve_idempotency_key(Some("  key-1 "), first.clone()), "key-1");
    assert_eq!(resolve_idempotency_key(Some("   "), first.clone()), first);
    let task = followup_task_id(org, branch, kr, "key-1");
    assert_eq!(task, followup_task_id(org, branch, kr, "key-1"));
    assert_ne!(task, followup_task_id(org, branch, kr, "key-2"));
    assert_ne!(task, followup_task_id(org, branch, Uuid::from_u128(9), "key-1"));
}

#[test]
fn assignee_eligibility_management_and_task_open_rules() {
    assert_eq!(assignee_allowed(true, true, true, false), Ok(()));
    assert_eq!(assignee_allowed(true, true, false, true), Ok(()));
    assert_eq!(assignee_allowed(true, false, false, false), Ok(()));
    assert_eq!(assignee_allowed(false, true, true, false), Err("assignee_inactive"));
    assert_eq!(
        assignee_allowed(true, true, false, false),
        Err("assignee_not_in_branch")
    );
    assert!(is_open_task_status("todo"));
    assert!(is_open_task_status("in_progress"));
    assert!(!is_open_task_status("done"));
    assert!(!is_open_task_status("completed"));
    assert!(!is_open_task_status("cancelled"));
    assert!(manages_followup(false, true, false, false));
    assert!(manages_followup(false, false, true, false));
    assert!(manages_followup(true, false, false, false));
    assert!(!manages_followup(true, true, true, true));
    assert!(!manages_followup(false, false, false, false));
}

#[test]
fn malformed_followup_tags_are_unverifiable() {
    use crate::goals::followup_read::{verification_for_task, CheckInRow, TaskRow};
    let row = TaskRow {
        id: Uuid::from_u128(1),
        title: "Recovery".to_string(),
        status: "done".to_string(),
        priority: "high".to_string(),
        assignee_id: None,
        assignee_name: None,
        due_date: None,
        due_date_only: None,
        created_at: None,
        completed_at: Some(at(10, 10)),
        tags_json: "[]".to_string(),
    };
    let tags = vec!["goal-followup".to_string()];
    let readings = vec![CheckInRow {
        id: Uuid::from_u128(2),
        value: 100.0,
        source: "auto".to_string(),
        created_at: at(11, 9),
    }];
    let verification = verification_for_task(&row, &tags, &readings);
    assert_eq!(verification["verified"], false);
    assert_eq!(verification["status"], "unverifiable");
}
