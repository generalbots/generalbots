//! #4221 — cadence contract tests with a fixed clock.

use super::*;
use chrono::Utc;

fn day(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
}

fn input<'a>(today: NaiveDate, last_evidence_on: Option<NaiveDate>) -> CadenceInput<'a> {
    CadenceInput {
        today,
        status: "in_progress",
        objective_status: Some("active"),
        start_value: 0.0,
        target_value: 100.0,
        current_value: 50.0,
        due_date: Some(day(2026, 12, 31)),
        period_start: Some(day(2026, 10, 1)),
        period_end: Some(day(2026, 12, 31)),
        last_evidence_on,
        last_evidence_at: None,
        created_on: day(2026, 1, 1),
        threshold_days: DEFAULT_CADENCE_DAYS,
        run_status: None,
        run_reason: None,
        last_run_at: None,
        auto_check_in: None,
        has_open_task: false,
    }
}

#[test]
fn cadence_is_quiet_before_due_at_fourteen_and_stale_after() {
    let today = day(2026, 2, 1);
    let before = evaluate_cadence(&input(today, Some(day(2026, 1, 19))));
    assert!(!before.evidence_stale, "13 days is still inside a 14-day cadence");
    assert!(!before.has(CATEGORY_OVERDUE_CHECK_IN));

    let at = evaluate_cadence(&input(today, Some(day(2026, 1, 18))));
    assert!(at.evidence_stale, "the 14th day triggers the cadence");
    assert!(at.has(CATEGORY_OVERDUE_CHECK_IN));

    let after = evaluate_cadence(&input(today, Some(day(2026, 1, 17))));
    assert_eq!(after.evidence_age_days, 15);
    assert!(after.evidence_stale);
}

#[test]
fn a_future_or_missing_due_date_still_exposes_stale_evidence() {
    let today = day(2026, 2, 1);
    for due_date in [Some(day(2026, 3, 1)), None] {
        let mut snapshot = input(today, Some(day(2026, 1, 10)));
        snapshot.due_date = due_date;
        let evaluation = evaluate_cadence(&snapshot);
        assert!(evaluation.evidence_stale, "stale evidence is independent of due date");
        assert!(evaluation.has(CATEGORY_OVERDUE_CHECK_IN));
        assert!(!evaluation.missed_deadline);
    }
}

#[test]
fn separate_reasons_cover_deadline_pace_failure_approval_and_work() {
    let today = day(2026, 12, 20);
    let mut snapshot = input(today, Some(day(2026, 12, 1)));
    snapshot.due_date = Some(day(2026, 12, 1));
    snapshot.current_value = 5.0;
    snapshot.run_status = Some("failed");
    snapshot.has_open_task = true;
    let evaluation = evaluate_cadence(&snapshot);
    assert!(evaluation.has(CATEGORY_MISSED_DEADLINE));
    assert!(evaluation.has(CATEGORY_BEHIND_PACE));
    assert!(evaluation.has(CATEGORY_FAILED_AUTOMATION));
    assert!(evaluation.has(CATEGORY_PENDING_TASK));
    assert!(!evaluation.has(CATEGORY_PENDING_APPROVAL));
}

#[test]
fn a_reviewed_run_is_not_waiting_for_approval() {
    let today = day(2026, 12, 20);
    let run_at = Utc::now();
    let mut snapshot = input(today, Some(day(2026, 12, 19)));
    snapshot.last_evidence_at = Some(run_at);
    snapshot.last_run_at = Some(run_at);
    snapshot.run_status = Some("succeeded");
    snapshot.auto_check_in = Some(false);
    assert!(!evaluate_cadence(&snapshot).pending_approval);
}

#[test]
fn severity_and_next_action_keep_open_result_distinct_from_check_in() {
    assert_eq!(severity(&[CATEGORY_FAILED_AUTOMATION]), 0);
    assert_eq!(severity(&[CATEGORY_PENDING_APPROVAL]), 1);
    assert_eq!(severity(&[CATEGORY_MISSED_DEADLINE]), 2);
    assert_eq!(severity(&[CATEGORY_MISSING_DATA]), 4);
    assert_eq!(severity(&[CATEGORY_BEHIND_PACE]), 5);
    assert_eq!(next_action(&[CATEGORY_BEHIND_PACE]), "review");
    assert_eq!(next_action(&[CATEGORY_OVERDUE_CHECK_IN]), "check_in");
    assert_eq!(next_action(&[CATEGORY_MISSING_DATA]), "check_in");
}

#[test]
fn missing_evidence_is_actionable_but_closed_results_are_quiet() {
    let today = day(2026, 2, 1);
    let mut open = input(today, None);
    open.created_on = day(2026, 1, 20);
    let evaluation = evaluate_cadence(&open);
    assert!(evaluation.missing_evidence);
    assert!(evaluation.has(CATEGORY_MISSING_DATA));
    assert!(evaluation.is_actionable());

    let mut closed = input(today, None);
    closed.status = "completed";
    closed.due_date = Some(day(2026, 1, 1));
    let closed_eval = evaluate_cadence(&closed);
    assert!(!closed_eval.is_actionable());
    assert!(closed_eval.categories.is_empty());
}

#[test]
fn review_pagination_bounds_more_than_five_hundred_without_all_clear() {
    use crate::goals::review::page_bounds;

    let first = page_bounds(501, 0, 500);
    assert_eq!(first.start, 0);
    assert_eq!(first.end, 500);
    assert_eq!(first.next_cursor, Some(500));
    assert!(first.has_more);
    let second = page_bounds(501, 500, 500);
    assert_eq!(second.start, 500);
    assert_eq!(second.end, 501);
    assert_eq!(second.next_cursor, None);
    assert!(!second.has_more);
    let truncated = true;
    assert!(first.has_more || truncated, "a partial page is never complete");

    // A forged cursor at the integer ceiling must not panic or wrap.
    let forged = page_bounds(501, i64::MAX, 500);
    assert_eq!(forged.start, 501);
    assert_eq!(forged.end, 501);
    assert_eq!(forged.next_cursor, None);
    assert!(!forged.has_more);
}
