//! Executed tests for the checkpoint ledger vocabulary (#3226).

use chrono::Utc;

use super::run_ledger::{
    checkpoint_page, ledger_outcome, retry_budget, CheckpointEntry, DEFAULT_CHECKPOINT_PAGE,
    LEDGER_FAILED, LEDGER_INTERRUPTED, LEDGER_PAUSED, LEDGER_SUCCEEDED, MAX_CHECKPOINT_PAGE,
};
use super::run_policy::{FailureBudget, MAX_MAX_FAILURES, MIN_MAX_FAILURES};

fn entry(outcome: &str, value: Option<f64>) -> CheckpointEntry {
    CheckpointEntry {
        slot: 1,
        started_at: Utc::now(),
        finished_at: Some(Utc::now()),
        outcome: outcome.to_string(),
        reason: None,
        output: Some("output".to_string()),
        value,
        checkin_source: None,
        duration_ms: Some(10),
    }
}

#[test]
fn the_ledger_outcome_marks_retries_and_the_budget_pause() {
    assert_eq!(ledger_outcome(false, "running"), LEDGER_SUCCEEDED);
    assert_eq!(ledger_outcome(false, "completed"), LEDGER_SUCCEEDED);
    assert_eq!(ledger_outcome(true, "running"), LEDGER_FAILED);
    assert_eq!(ledger_outcome(true, "paused"), LEDGER_PAUSED);
    assert_ne!(LEDGER_INTERRUPTED, LEDGER_FAILED);
}

#[test]
fn only_a_success_with_a_value_is_a_checkin_source() {
    assert!(entry(LEDGER_SUCCEEDED, Some(4.0)).recorded_a_value());
    assert!(!entry(LEDGER_SUCCEEDED, None).recorded_a_value());
    assert!(!entry(LEDGER_FAILED, Some(4.0)).recorded_a_value());
    assert!(!entry(LEDGER_PAUSED, None).recorded_a_value());
}

#[test]
fn the_checkpoint_page_is_bounded() {
    assert_eq!(checkpoint_page(None), DEFAULT_CHECKPOINT_PAGE);
    assert_eq!(checkpoint_page(Some(0)), 1);
    assert_eq!(checkpoint_page(Some(10)), 10);
    assert_eq!(checkpoint_page(Some(i64::MAX)), MAX_CHECKPOINT_PAGE);
    assert!(MAX_CHECKPOINT_PAGE >= DEFAULT_CHECKPOINT_PAGE);
}

#[test]
fn the_retry_budget_counts_consecutive_failures_and_pauses_at_the_limit() {
    let budget = FailureBudget::new(0, 3);
    assert_eq!(budget.retries_remaining(), 3);
    assert!(!budget.exhausted());
    let one = budget.after_failure();
    assert_eq!(one.failures, 1);
    assert_eq!(one.retries_remaining(), 2);
    assert!(!one.exhausted());
    let three = one.after_failure().after_failure();
    assert_eq!(three.failures, 3);
    assert!(
        three.exhausted(),
        "the attempt that reaches the budget pauses"
    );
    assert!(FailureBudget::new(2, 3).after_failure().exhausted());
    assert_eq!(
        FailureBudget::new(2, 3).after_success().failures,
        0,
        "a retried success resets the streak"
    );
}

#[test]
fn the_retry_budget_clamps_the_configured_maximum() {
    assert_eq!(
        FailureBudget::new(0, 0).max_failures,
        MIN_MAX_FAILURES,
        "a zero budget is not a licence to pause immediately"
    );
    assert_eq!(FailureBudget::new(0, 999).max_failures, MAX_MAX_FAILURES);
    assert_eq!(retry_budget(1, 0).max_failures, MIN_MAX_FAILURES);
    assert_eq!(retry_budget(4, 3).retries_remaining(), 0);
    assert!(retry_budget(4, 3).exhausted());
}
