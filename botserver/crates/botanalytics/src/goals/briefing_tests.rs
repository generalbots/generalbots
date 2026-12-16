//! #4221 — offline tests of briefing change classification and dedupe keys.

use super::*;
use chrono::{NaiveDate, TimeZone, Utc};

fn at(year: i32, month: u32, day: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(year, month, day, 12, 0, 0)
        .single()
        .unwrap_or_default()
}

fn item() -> ReviewItem {
    ReviewItem {
        objective_id: Uuid::from_u128(1),
        objective_title: "Objective".to_string(),
        key_result_id: Uuid::from_u128(2),
        key_result_title: "Result".to_string(),
        period: "q4-2026".to_string(),
        level: "team".to_string(),
        owner_id: Uuid::from_u128(3),
        owner_name: Some("Ada".to_string()),
        unit: Some("days".to_string()),
        department_id: None,
        team_id: None,
        team_name: None,
        department_name: None,
        baseline: 45.0,
        current: 45.0,
        target: 30.0,
        trend: None,
        key_result_created_at: at(2026, 11, 1),
        last_evidence_at: Some(at(2026, 12, 1)),
        last_evidence_source: Some("auto".to_string()),
        previous_evidence_at: Some(at(2026, 11, 20)),
        due_date: Some(NaiveDate::from_ymd_opt(2026, 12, 20).unwrap_or_default()),
        days_overdue: None,
        evidence_age_days: 15,
        has_data: true,
        categories: vec!["behind_pace"],
        reasons: vec!["behind_pace"],
        next_action: "review",
        next_run_at: None,
        run_id: None,
        run_status: None,
        run_reason: None,
        task_id: None,
        task_title: None,
    }
}

#[test]
fn first_review_and_zero_change_are_distinguished_by_key() {
    let now = at(2026, 12, 16);
    let key = week_key(Uuid::from_u128(1), Uuid::from_u128(2), Some("q4-2026"), now);
    let same_week = week_key(
        Uuid::from_u128(1),
        Uuid::from_u128(2),
        Some("q4-2026"),
        at(2026, 12, 18),
    );
    assert_eq!(key, same_week, "retrying the same weekly job reuses the key");
    assert_ne!(
        key,
        week_key(Uuid::from_u128(1), Uuid::from_u128(2), Some("q1-2027"), now),
        "another period is another briefing"
    );
}

#[test]
fn change_classification_marks_new_worsened_and_unresolved() {
    let since = at(2026, 12, 10);
    let mut snapshot = item();
    assert_eq!(classify_change(&snapshot, since), "unresolved");
    snapshot.last_evidence_at = Some(at(2026, 12, 12));
    snapshot.trend = Some(5.0);
    assert_eq!(classify_change(&snapshot, since), "worsened");
    snapshot.previous_evidence_at = None;
    assert_eq!(classify_change(&snapshot, since), "new");
}

#[test]
fn recovery_proposal_has_supporting_evidence_and_needs_confirmation() {
    let proposal = recovery_proposal(&item());
    assert_eq!(proposal["expected_value"], 30.0);
    assert_eq!(proposal["direction"], "decrease");
    assert_eq!(proposal["requires_preview"], true);
    assert_eq!(proposal["requires_approval"], true);
    assert!(proposal["supporting_evidence"]["last_evidence_at"].is_string());
}
