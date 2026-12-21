//! Executed tests for the goal-run checkpoint engine (#3223).

use std::sync::atomic::Ordering;
use std::time::Duration;

use chrono::Utc;

use super::goal_schedule::ScheduleMode;
use super::run_policy::{
    slot_for, CHECKIN_SOURCE_AUTO, CHECKIN_SOURCE_DEMO, REASON_DEMO_DISABLED,
    REASON_DUPLICATE_SLOT, REASON_FAILURE_LIMIT, REASON_NOT_DUE, REASON_NO_PROGRAM,
    REASON_PROGRAM_FAILED, REASON_RUN_TIMEOUT,
};
use super::run_state::{execute_slot, RunSlot, SlotReport, WorkOutcome};
use super::scoring::ScoringType;
use super::run_state_test_support::{demo_run, lock, real_run, store_with, tick, tick_at, FakeWork};

#[tokio::test]
async fn demo_off_does_not_simulate_and_leaves_the_kr_alone() {
    let store = store_with(demo_run());
    let work = FakeWork::new(WorkOutcome::success("unused".to_string(), None));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "running", "a demo failure retries");
    assert!(outcome.failed);
    assert_eq!(outcome.reason.as_deref(), Some(REASON_DEMO_DISABLED));
    assert!(outcome.value.is_none());
    assert!(outcome.checkin_source.is_none());
    assert!(lock(&store.checkins).is_empty(), "a KR must not move");
    assert_eq!(work.calls.load(Ordering::SeqCst), 0, "work must not run");
}

#[tokio::test]
async fn demo_on_simulates_but_flags_the_checkin_as_demo() {
    let store = store_with(demo_run());
    let work = FakeWork::new(WorkOutcome::success("unused".to_string(), None));
    let report = tick(&store, &work, true).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "running");
    assert_eq!(outcome.value, Some(3.0));
    assert_eq!(outcome.checkin_source, Some(CHECKIN_SOURCE_DEMO));
    assert_eq!(
        lock(&store.checkins).as_slice(),
        &[(3.0, "demo".to_string())]
    );
}

#[tokio::test]
async fn a_real_run_without_work_is_not_a_simulation() {
    let run = RunSlot {
        program_ref: None,
        has_metric_source: false,
        ..real_run()
    };
    let store = store_with(run);
    let work = FakeWork::new(WorkOutcome::success("unused".to_string(), None));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(
        outcome.status, "running",
        "the run retries within its budget"
    );
    assert!(outcome.failed);
    assert_eq!(outcome.reason.as_deref(), Some(REASON_NO_PROGRAM));
    assert!(lock(&store.checkins).is_empty());
}

#[tokio::test]
async fn a_program_failure_does_not_advance_the_key_result() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::failure(
        REASON_PROGRAM_FAILED,
        "restock failed: supplier 500".to_string(),
    ));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(
        outcome.status, "running",
        "below the budget the run retries"
    );
    assert!(outcome.failed);
    assert_eq!(outcome.reason.as_deref(), Some(REASON_PROGRAM_FAILED));
    assert!(outcome.value.is_none());
    assert!(lock(&store.checkins).is_empty(), "a KR must not move");
    assert!(outcome.output.contains("supplier 500"));
}

#[tokio::test]
async fn a_successful_program_writes_source_auto_only_when_enabled() {
    let with_auto = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 42}"#.to_string(), None));
    let report = tick(&with_auto, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.value, Some(42.0));
    assert_eq!(outcome.checkin_source, Some(CHECKIN_SOURCE_AUTO));
    assert_eq!(lock(&with_auto.checkins).len(), 1);

    let manual = store_with(RunSlot {
        auto_check_in: false,
        ..real_run()
    });
    let report = tick(&manual, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.value, Some(42.0), "the result is still recorded");
    assert!(outcome.checkin_source.is_none());
    assert!(lock(&manual.checkins).is_empty(), "no check-in requested");
}

#[tokio::test]
async fn a_duplicate_slot_is_skipped_without_running_the_program_again() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 5}"#.to_string(), None));
    let now = Utc::now();
    let slot = slot_for(now.timestamp(), 60);
    lock(&store.claimed).insert(slot);
    let report = execute_slot(&store, &work, "run-1", now, false)
        .await
        .unwrap_or_else(|error| panic!("engine refused: {error}"));
    match report {
        SlotReport::Skipped { reason, .. } => assert_eq!(reason, REASON_DUPLICATE_SLOT),
        other => panic!("expected a skipped slot, got {other:?}"),
    }
    assert_eq!(work.calls.load(Ordering::SeqCst), 0);
    assert!(lock(&store.checkins).is_empty());
    assert_eq!(store.claims.load(Ordering::SeqCst), 1);
}

#[tokio::test(start_paused = true)]
async fn a_stuck_program_times_out_and_is_recorded_as_failed() {
    let store = store_with(RunSlot {
        timeout_seconds: 1,
        ..real_run()
    });
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 1}"#.to_string(), None))
        .slow(Duration::from_secs(600));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "running", "a timeout is retried");
    assert!(outcome.failed);
    assert_eq!(outcome.reason.as_deref(), Some(REASON_RUN_TIMEOUT));
    assert!(outcome.value.is_none());
    assert!(lock(&store.checkins).is_empty());
}

#[tokio::test]
async fn recorded_output_is_capped_and_a_run_that_is_not_running_is_skipped() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::success("x".repeat(10_000), None));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert!(outcome.output.chars().count() <= 4_001);

    let paused = store_with(RunSlot {
        status: "paused".to_string(),
        ..real_run()
    });
    let report = tick(&paused, &work, false).await;
    assert!(report.outcome().is_none());
    assert_eq!(
        work.calls.load(Ordering::SeqCst),
        1,
        "only the first tick ran"
    );
}

#[tokio::test]
async fn a_failure_counts_toward_the_configured_policy() {
    let store = store_with(RunSlot {
        failure_count: 1,
        max_failures: 3,
        ..real_run()
    });
    let work = FakeWork::new(WorkOutcome::failure(
        REASON_PROGRAM_FAILED,
        "supplier 500".to_string(),
    ));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "running", "below the limit the run retries");
    assert!(outcome.failed);
    assert_eq!(outcome.failure_count, Some(2));
    assert_eq!(outcome.reason.as_deref(), Some(REASON_PROGRAM_FAILED));
    assert!(lock(&store.checkins).is_empty(), "a KR must never move");
}

#[tokio::test]
async fn reaching_the_failure_limit_pauses_the_run() {
    let store = store_with(RunSlot {
        failure_count: 2,
        max_failures: 3,
        ..real_run()
    });
    let work = FakeWork::new(WorkOutcome::failure(REASON_RUN_TIMEOUT, String::new()));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "paused");
    assert_eq!(outcome.reason.as_deref(), Some(REASON_FAILURE_LIMIT));
    assert_eq!(outcome.failure_count, Some(3));
    assert!(
        matches!(report, SlotReport::Failed(_)),
        "the runner must stop retrying"
    );
    assert!(lock(&store.checkins).is_empty());
}

#[tokio::test]
async fn a_success_resets_the_failure_streak() {
    let store = store_with(RunSlot {
        failure_count: 2,
        max_failures: 3,
        ..real_run()
    });
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 7}"#.to_string(), None));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "running");
    assert_eq!(outcome.failure_count, Some(0));
    assert_eq!(outcome.reason, None);
}

#[tokio::test]
async fn a_cron_run_does_not_fire_before_its_first_occurrence() {
    let now = Utc::now();
    let store = store_with(RunSlot {
        schedule_mode: ScheduleMode::Cron,
        cron: Some("0 0 1 1 *".to_string()),
        cron_tz: "UTC".to_string(),
        created_at: now,
        ..real_run()
    });
    let work = FakeWork::new(WorkOutcome::success("unused".to_string(), None));
    let report = execute_slot(&store, &work, "run-1", now, false)
        .await
        .unwrap_or_else(|error| panic!("engine refused: {error}"));
    match report {
        SlotReport::Skipped { reason, .. } => assert_eq!(reason, REASON_NOT_DUE),
        other => panic!("expected not due, got {other:?}"),
    }
    assert_eq!(work.calls.load(Ordering::SeqCst), 0);
    assert_eq!(store.claims.load(Ordering::SeqCst), 0, "no slot is claimed");
    assert!(lock(&store.checkins).is_empty());
}

#[tokio::test]
async fn a_due_cron_occurrence_runs_once_per_slot() {
    let now = Utc::now();
    let store = store_with(RunSlot {
        schedule_mode: ScheduleMode::Cron,
        cron: Some("* * * * *".to_string()),
        cron_tz: "UTC".to_string(),
        created_at: now - chrono::Duration::minutes(2),
        ..real_run()
    });
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 1}"#.to_string(), None));
    let first = tick(&store, &work, false).await;
    assert!(matches!(first, SlotReport::Recorded(_)));
    let second = execute_slot(&store, &work, "run-1", now, false)
        .await
        .unwrap_or_else(|error| panic!("engine refused: {error}"));
    match second {
        SlotReport::Skipped { reason, .. } => assert_eq!(reason, REASON_DUPLICATE_SLOT),
        other => panic!("expected the same occurrence to be skipped, got {other:?}"),
    }
    assert_eq!(work.calls.load(Ordering::SeqCst), 1);
}


#[tokio::test]
async fn a_reduction_goal_keeps_running_until_the_measured_value_reaches_target() {
    let run = RunSlot {
        start_value: Some(60.0),
        current_value: Some(60.0),
        last_value: Some(60.0),
        target_value: Some(30.0),
        scoring_type: ScoringType::Inverse,
        ..real_run()
    };
    let store = store_with(run);
    let work = FakeWork::sequence(vec![
        WorkOutcome::success(r#"{"value": 75}"#.to_string(), None),
        WorkOutcome::success(r#"{"value": 45}"#.to_string(), None),
        WorkOutcome::success(r#"{"value": 30}"#.to_string(), None),
    ]);
    let base = Utc::now();
    let first = tick_at(&store, &work, base, false).await;
    let first_outcome = first.outcome().cloned().unwrap_or_default();
    assert_eq!(first_outcome.status, "running", "75 is 0%, not complete");
    assert_eq!(first_outcome.value, Some(75.0));

    let second = tick_at(&store, &work, base + chrono::Duration::seconds(61), false).await;
    let second_outcome = second.outcome().cloned().unwrap_or_default();
    assert_eq!(second_outcome.status, "running", "45 is 50%, halfway");
    assert_eq!(second_outcome.value, Some(45.0));

    let third = tick_at(&store, &work, base + chrono::Duration::seconds(122), false).await;
    let third_outcome = third.outcome().cloned().unwrap_or_default();
    assert_eq!(third_outcome.status, "completed", "30 reaches the target");
    assert_eq!(third_outcome.value, Some(30.0));

    // The completed run does not execute or write another check-in on the next tick.
    let next = tick_at(&store, &work, base + chrono::Duration::seconds(183), false).await;
    assert!(next.outcome().is_none());
    assert_eq!(lock(&store.checkins).len(), 3, "one check-in per recorded slot");
    assert_eq!(lock(&store.ledger).len(), 3, "next tick wrote no ledger row");
    assert_eq!(work.calls.load(Ordering::SeqCst), 3);

    // Overshooting the reduction target is also complete.
    let overshoot = RunSlot {
        start_value: Some(60.0),
        current_value: Some(30.0),
        last_value: Some(30.0),
        target_value: Some(30.0),
        scoring_type: ScoringType::Inverse,
        ..real_run()
    };
    let store = store_with(overshoot);
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 25}"#.to_string(), None));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "completed", "25 is past 30");
    assert_eq!(lock(&store.checkins).len(), 1);
}

#[tokio::test]
async fn an_increasing_goal_uses_its_baseline_and_stays_running_at_halfway() {
    let store = store_with(RunSlot {
        start_value: Some(40.0),
        current_value: Some(40.0),
        last_value: Some(40.0),
        target_value: Some(100.0),
        scoring_type: ScoringType::Linear,
        ..real_run()
    });
    let work = FakeWork::sequence(vec![
        WorkOutcome::success(r#"{"value": 70}"#.to_string(), None),
        WorkOutcome::success(r#"{"value": 100}"#.to_string(), None),
    ]);
    let base = Utc::now();
    let halfway = tick_at(&store, &work, base, false).await;
    assert_eq!(halfway.outcome().unwrap().status, "running");
    let complete = tick_at(&store, &work, base + chrono::Duration::seconds(61), false).await;
    assert_eq!(complete.outcome().unwrap().status, "completed");
    assert_eq!(lock(&store.checkins).len(), 2);
}

#[tokio::test]
async fn missing_evidence_and_binary_rounding_follow_the_shared_predicate() {
    // Work that reports no value leaves the run running for the next tick.
    let store = store_with(real_run());
    let work = FakeWork::sequence(vec![
        WorkOutcome::success("no number yet".to_string(), None),
        WorkOutcome::success(r#"{"value": 100}"#.to_string(), None),
    ]);
    let base = Utc::now();
    let first = tick_at(&store, &work, base, false).await;
    let first_outcome = first.outcome().cloned().unwrap_or_default();
    assert_eq!(first_outcome.status, "running");
    assert!(first_outcome.value.is_none());
    assert!(lock(&store.checkins).is_empty());
    let second = tick_at(&store, &work, base + chrono::Duration::seconds(61), false).await;
    assert_eq!(second.outcome().cloned().unwrap_or_default().status, "completed");

    // A binary goal completes only on its target value (1).
    let binary = RunSlot {
        start_value: Some(0.0),
        current_value: Some(0.0),
        last_value: Some(0.0),
        target_value: Some(1.0),
        scoring_type: ScoringType::Binary,
        ..real_run()
    };
    let store = store_with(binary);
    let work = FakeWork::sequence(vec![
        WorkOutcome::success(r#"{"value": 0}"#.to_string(), None),
        WorkOutcome::success(r#"{"value": 1}"#.to_string(), None),
    ]);
    let base = Utc::now();
    assert_eq!(
        tick_at(&store, &work, base, false)
            .await
            .outcome()
            .cloned()
            .unwrap_or_default()
            .status,
        "running"
    );
    assert_eq!(
        tick_at(&store, &work, base + chrono::Duration::seconds(61), false)
            .await
            .outcome()
            .cloned()
            .unwrap_or_default()
            .status,
        "completed"
    );

    // Rounding near the threshold must not stop a linear goal early.
    let near = RunSlot {
        start_value: Some(0.0),
        current_value: Some(0.0),
        last_value: Some(0.0),
        target_value: Some(100.0),
        scoring_type: ScoringType::Linear,
        ..real_run()
    };
    let store = store_with(near);
    let work = FakeWork::sequence(vec![
        WorkOutcome::success(r#"{"value": 99.999}"#.to_string(), None),
        WorkOutcome::success(r#"{"value": 100}"#.to_string(), None),
    ]);
    let base = Utc::now();
    assert_eq!(
        tick_at(&store, &work, base, false)
            .await
            .outcome()
            .cloned()
            .unwrap_or_default()
            .status,
        "running"
    );
    assert_eq!(
        tick_at(&store, &work, base + chrono::Duration::seconds(61), false)
            .await
            .outcome()
            .cloned()
            .unwrap_or_default()
            .status,
        "completed"
    );
}

#[test]
fn run_slot_reached_target_is_unrounded_and_direction_aware() {
    let reduction = RunSlot {
        start_value: Some(60.0),
        target_value: Some(30.0),
        scoring_type: ScoringType::Inverse,
        ..real_run()
    };
    assert!(!reduction.reached_target(30.001), "unrounded near miss");
    assert!(reduction.reached_target(30.0));
    assert!(reduction.reached_target(25.0));
    assert!(!reduction.reached_target(f64::NAN));

    let linear_reduction = RunSlot {
        start_value: Some(60.0),
        target_value: Some(30.0),
        scoring_type: ScoringType::Linear,
        ..real_run()
    };
    assert!(!linear_reduction.reached_target(30.001));
    assert!(linear_reduction.reached_target(30.0));

    // Without a stored baseline, a reduction target is still lower-is-better.
    let no_baseline = RunSlot {
        start_value: None,
        target_value: Some(30.0),
        scoring_type: ScoringType::Inverse,
        ..real_run()
    };
    assert!(!no_baseline.reached_target(31.0));
    assert!(no_baseline.reached_target(30.0));
    assert!(no_baseline.reached_target(25.0));
    assert!(!no_baseline.reached_target(f64::INFINITY));
}
