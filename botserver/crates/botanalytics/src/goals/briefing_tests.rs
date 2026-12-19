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

fn snapshot_with(items: Vec<ReviewItem>, truncated: bool) -> ReviewSnapshot {
    ReviewSnapshot {
        items,
        counts: std::collections::BTreeMap::new(),
        filter_options: ReviewFilterOptions::default(),
        authorized_total: 4,
        truncated,
        threshold_days: 14,
        generated_at: at(2026, 12, 16),
    }
}

#[test]
fn briefing_counts_evidence_and_decisions_stay_consistent() {
    let since = at(2026, 12, 10);
    let mut fresh = item();
    fresh.key_result_id = Uuid::from_u128(11);
    fresh.key_result_created_at = at(2026, 12, 12);
    fresh.last_evidence_at = Some(at(2026, 12, 14));
    fresh.categories = vec!["pending_approval"];
    fresh.reasons = vec!["pending_approval"];
    fresh.next_action = "review_outcome";

    let mut worsened = item();
    worsened.key_result_id = Uuid::from_u128(12);
    worsened.last_evidence_at = Some(at(2026, 12, 12));
    worsened.trend = Some(5.0);
    worsened.categories = vec!["behind_pace"];
    worsened.reasons = vec!["behind_pace"];

    let mut stale = item();
    stale.key_result_id = Uuid::from_u128(13);
    stale.last_evidence_at = Some(at(2026, 12, 1));
    stale.trend = None;
    stale.categories = vec!["overdue_check_in"];
    stale.reasons = vec!["overdue_check_in"];

    let mut missing = item();
    missing.key_result_id = Uuid::from_u128(14);
    missing.last_evidence_at = None;
    missing.has_data = false;
    missing.categories = vec!["missing_data", "overdue_check_in"];
    missing.reasons = vec!["missing_data", "overdue_check_in"];

    let recovered = vec![RecoveredRisk {
        key_result_id: Uuid::from_u128(20),
        key_result_title: "Recovered".to_string(),
        objective_id: Uuid::from_u128(21),
        objective_title: "Objective".to_string(),
        owner_id: Uuid::from_u128(22),
        owner_name: Some("Ada".to_string()),
        resolved_at: Some(at(2026, 12, 13)),
    }];
    let briefing = build_briefing(
        &snapshot_with(vec![fresh, worsened, stale, missing], false),
        recovered,
        false,
        since,
        &ReviewFilters::default(),
    );
    assert_eq!(briefing["counts"]["new"], 1);
    assert_eq!(briefing["counts"]["worsened"], 1);
    assert_eq!(briefing["counts"]["unresolved"], 2);
    assert_eq!(briefing["counts"]["recovered"], 1);
    assert_eq!(briefing["total_actionable"], 4);
    assert_eq!(briefing["complete"], true);

    let stale_rows = briefing["stale_evidence"].as_array().cloned().unwrap_or_default();
    assert_eq!(stale_rows.len(), 2, "fresh evidence stays out of stale evidence");
    assert!(stale_rows.iter().all(|row| {
        let id = row["key_result_id"].as_str().unwrap_or_default();
        id == Uuid::from_u128(13).to_string() || id == Uuid::from_u128(14).to_string()
    }));

    let decisions = briefing["decisions"].as_array().cloned().unwrap_or_default();
    assert_eq!(decisions.len(), 4);
    assert!(decisions.iter().all(|decision| {
        decision["recovery_proposal"]["requires_preview"] == true
            && decision["recovery_proposal"]["supporting_evidence"].is_object()
            && decision["categories"].is_array()
            && decision["due_date"].is_string()
            && decision["last_evidence_source"].is_string()
    }));
    let items = briefing["items"].as_array().cloned().unwrap_or_default();
    assert_eq!(items.len(), 4);
    assert_eq!(briefing["changes"], briefing["items"]);
}

#[test]
fn truncated_briefing_is_never_complete() {
    let briefing = build_briefing(
        &snapshot_with(vec![item()], true),
        Vec::new(),
        false,
        at(2026, 12, 10),
        &ReviewFilters::default(),
    );
    assert_eq!(briefing["complete"], false);
    assert_eq!(briefing["truncated"], true);
}

#[test]
fn only_stale_or_missing_evidence_needs_evidence_attention() {
    let mut fresh = item();
    fresh.categories = vec!["behind_pace"];
    assert!(!needs_evidence_attention(&fresh));
    fresh.categories = vec!["overdue_check_in"];
    assert!(needs_evidence_attention(&fresh));
    fresh.categories = vec!["missing_data"];
    assert!(needs_evidence_attention(&fresh));
}
