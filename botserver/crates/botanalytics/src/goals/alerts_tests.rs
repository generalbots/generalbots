//! Pure tests for the goals alert state machine (#3217).
//!
//! The database pass delegates every decision to `alerts::decide` and the two
//! signal builders, so these tests pin the semantics the acceptance criteria
//! name: one alert per crossing, no duplicate while live, re-arm after a
//! recovery (acknowledgement included) and a nudge that clears the moment a
//! check-in lands.

use super::*;

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
}

/// Replays one evaluation over an in-memory alert ledger.
fn evaluate_ledger(ledger: &mut Vec<AlertState>, active: bool) -> AlertAction {
    let action = decide(ledger, active);
    match action {
        AlertAction::Insert => ledger.push(AlertState::Open),
        AlertAction::Resolve => {
            for state in ledger.iter_mut() {
                *state = AlertState::Resolved;
            }
        }
        AlertAction::Keep => {}
    }
    action
}

#[test]
fn a_crossing_inserts_exactly_one_alert() {
    let mut ledger = Vec::new();
    assert_eq!(evaluate_ledger(&mut ledger, true), AlertAction::Insert);
    assert_eq!(ledger, vec![AlertState::Open]);
}

#[test]
fn no_duplicate_while_the_alert_is_live() {
    let mut ledger = vec![AlertState::Open];
    assert_eq!(evaluate_ledger(&mut ledger, true), AlertAction::Keep);
    assert_eq!(ledger, vec![AlertState::Open]);
}

#[test]
fn acknowledgement_keeps_dedup_then_a_recovery_rearms_the_rule() {
    let mut ledger = vec![AlertState::Acked];
    assert_eq!(evaluate_ledger(&mut ledger, true), AlertAction::Keep);
    assert_eq!(evaluate_ledger(&mut ledger, false), AlertAction::Resolve);
    assert_eq!(evaluate_ledger(&mut ledger, false), AlertAction::Keep);
    assert_eq!(evaluate_ledger(&mut ledger, true), AlertAction::Insert);
    assert_eq!(ledger.len(), 2);
    assert_eq!(ledger[0], AlertState::Resolved);
    assert_eq!(ledger[1], AlertState::Open);
}

#[test]
fn closed_condition_without_a_live_alert_changes_nothing() {
    let mut ledger = Vec::new();
    assert_eq!(evaluate_ledger(&mut ledger, false), AlertAction::Keep);
    assert!(ledger.is_empty());
}

fn signal(
    rule: AlertRuleKind,
    threshold_days: Option<i32>,
    status: &str,
    current_value: f64,
    due_date: Option<NaiveDate>,
    last_check_in: Option<NaiveDate>,
    today: NaiveDate,
) -> bool {
    let (active, _) = key_result_signal(&KeyResultSignal {
        rule,
        threshold_days,
        today,
        status,
        start_value: 0.0,
        target_value: 100.0,
        current_value,
        due_date,
        period_start: Some(date(2026, 1, 1)),
        period_end: Some(date(2026, 4, 1)),
        last_check_in,
        created_on: date(2026, 1, 1),
    });
    active
}

#[test]
fn a_behind_key_result_with_a_stale_check_in_is_nudged_once() {
    let today = date(2026, 3, 1);
    assert!(signal(
        AlertRuleKind::CheckInOverdue,
        Some(14),
        "at_risk",
        10.0,
        None,
        Some(date(2026, 2, 1)),
        today,
    ));
    assert!(signal(
        AlertRuleKind::CheckInOverdue,
        Some(14),
        "in_progress",
        10.0,
        None,
        Some(date(2026, 2, 1)),
        today,
    ));
}

#[test]
fn the_nudge_clears_on_the_day_a_check_in_lands() {
    let today = date(2026, 3, 1);
    assert!(!signal(
        AlertRuleKind::CheckInOverdue,
        Some(14),
        "at_risk",
        10.0,
        None,
        Some(today),
        today,
    ));
}

#[test]
fn an_on_track_key_result_is_nudged_when_the_check_in_is_stale() {
    let today = date(2026, 1, 11);
    // Evidence age is its own reason: 71 days without evidence is stale even
    // when the value is healthy and the goal is on pace.
    assert!(signal(
        AlertRuleKind::CheckInOverdue,
        Some(14),
        "in_progress",
        20.0,
        None,
        Some(date(2025, 11, 1)),
        today,
    ));
    // Inside the 14-day cadence it stays quiet.
    assert!(!signal(
        AlertRuleKind::CheckInOverdue,
        Some(14),
        "in_progress",
        20.0,
        None,
        Some(date(2025, 12, 29)),
        today,
    ));
}

#[test]
fn check_in_overdue_does_not_fire_for_a_completed_key_result() {
    let today = date(2026, 3, 1);
    assert!(!signal(
        AlertRuleKind::CheckInOverdue,
        Some(14),
        "completed",
        100.0,
        None,
        Some(date(2026, 1, 1)),
        today,
    ));
}

#[test]
fn due_soon_uses_the_threshold_window_and_ignores_completed() {
    let today = date(2026, 3, 1);
    assert!(signal(
        AlertRuleKind::DueSoon,
        Some(7),
        "in_progress",
        40.0,
        Some(date(2026, 3, 5)),
        Some(today),
        today,
    ));
    assert!(!signal(
        AlertRuleKind::DueSoon,
        Some(7),
        "in_progress",
        40.0,
        Some(date(2026, 4, 5)),
        Some(today),
        today,
    ));
    assert!(!signal(
        AlertRuleKind::DueSoon,
        Some(7),
        "completed",
        100.0,
        Some(date(2026, 3, 5)),
        Some(today),
        today,
    ));
}

#[test]
fn at_risk_and_target_hit_read_the_stored_status_and_value() {
    let today = date(2026, 3, 1);
    assert!(signal(
        AlertRuleKind::AtRisk,
        None,
        "at_risk",
        50.0,
        None,
        Some(today),
        today,
    ));
    assert!(!signal(
        AlertRuleKind::AtRisk,
        None,
        "in_progress",
        50.0,
        None,
        Some(today),
        today,
    ));
    assert!(signal(
        AlertRuleKind::TargetHit,
        None,
        "in_progress",
        100.0,
        None,
        Some(today),
        today,
    ));
}

#[test]
fn off_track_follows_the_derived_pace_not_only_the_manual_status() {
    let today = date(2026, 3, 1);
    assert!(signal(
        AlertRuleKind::OffTrack,
        None,
        "in_progress",
        5.0,
        None,
        Some(today),
        today,
    ));
    assert!(!signal(
        AlertRuleKind::OffTrack,
        None,
        "in_progress",
        90.0,
        None,
        Some(today),
        today,
    ));
}

#[test]
fn objective_due_soon_uses_the_period_end() {
    let input = ObjectiveSignal {
        rule: AlertRuleKind::DueSoon,
        threshold_days: Some(10),
        today: date(2026, 3, 1),
        status: "active",
        progress_percent: 40.0,
        period_end: Some(date(2026, 3, 8)),
    };
    let active = objective_signal(&input)
        .map(|(active, _)| active)
        .unwrap_or(false);
    assert!(active);

    let later = ObjectiveSignal {
        period_end: Some(date(2026, 6, 1)),
        ..input
    };
    let active = objective_signal(&later)
        .map(|(active, _)| active)
        .unwrap_or(true);
    assert!(!active);
}

#[test]
fn only_key_result_kinds_apply_to_an_objective_rule() {
    assert!(AlertRuleKind::AtRisk.applies_to(AlertScope::Objective));
    assert!(!AlertRuleKind::CheckInOverdue.applies_to(AlertScope::Objective));
    assert!(AlertRuleKind::TargetHit.applies_to(AlertScope::KeyResult));
}

#[test]
fn digest_counts_severities_and_window_and_branch_scope_reject_foreign_rows() {
    let counts = count_by_severity(["warning", "critical", "warning"]);
    assert_eq!(counts.get("warning"), Some(&2));
    assert_eq!(counts.get("critical"), Some(&1));
    assert_eq!(counts.get("info"), None);

    let now = Utc::now();
    assert!(within_window(now, now, 7));
    assert!(!within_window(now - chrono::Duration::days(8), now, 7));
    let branch = Uuid::new_v4();
    let other = Uuid::new_v4();
    let org = Uuid::new_v4();
    assert!(scope_ok(org, branch, org, branch));
    assert!(!scope_ok(org, other, org, branch));
    assert!(!scope_ok(other, branch, org, branch));
}

#[test]
fn in_app_alert_carries_the_titles_the_list_renders() {
    let alert = GoalAlert {
        id: Uuid::new_v4(),
        rule_id: None,
        rule_kind: "off_track".to_string(),
        scope: "key_result".to_string(),
        objective_id: Some(Uuid::new_v4()),
        key_result_id: Some(Uuid::new_v4()),
        owner_id: Some(Uuid::new_v4()),
        severity: "critical".to_string(),
        code: "goal_key_result_off_track".to_string(),
        state: "open".to_string(),
        payload: serde_json::json!({ "status": "off_track" }),
        objective_title: Some("Grow ARR".to_string()),
        key_result_title: Some("Reach 2M ARR".to_string()),
        created_at: Utc::now(),
        updated_at: Utc::now(),
        acked_at: None,
        acked_by: None,
        resolved_at: None,
    };
    let json = serde_json::to_value(&alert).unwrap_or_default();
    assert_eq!(json["objective_title"], "Grow ARR");
    assert_eq!(json["key_result_title"], "Reach 2M ARR");
    // The alert itself stays open: the in-app list only records delivery.
    assert_eq!(json["state"], "open");
}

#[test]
fn machine_labels_round_trip() {
    for kind in ALERT_RULE_KINDS {
        assert_eq!(AlertRuleKind::parse(kind.as_str()), Some(kind));
        assert!(kind.code().starts_with("goal_"));
        assert!(!kind.severity().is_empty());
    }
    assert_eq!(AlertScope::parse("key_result"), Some(AlertScope::KeyResult));
    assert_eq!(AlertScope::parse("okr"), Some(AlertScope::Objective));
    assert_eq!(AlertChannel::parse("email"), Some(AlertChannel::Email));
    assert_eq!(AlertState::parse("recognized"), None);
    assert_eq!(AlertState::parse("acked"), Some(AlertState::Acked));
}
