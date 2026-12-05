//! Executed tests for the goal-run checkpoint engine (#3223).

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use async_trait::async_trait;
use chrono::Utc;
use uuid::Uuid;

use super::run_policy::{
    parse_program_ref, slot_for, RunMode, CHECKIN_SOURCE_AUTO, CHECKIN_SOURCE_DEMO,
    REASON_DEMO_DISABLED, REASON_DUPLICATE_SLOT, REASON_FAILURE_LIMIT, REASON_NO_PROGRAM,
    REASON_NOT_DUE, REASON_PROGRAM_FAILED, REASON_RUN_TIMEOUT,
};
use super::goal_schedule::ScheduleMode;
use super::run_state::{
    execute_slot, RunSlot, RunStore, RunWork, SlotOutcome, SlotReport, WorkOutcome,
};

fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match cell.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

#[derive(Default)]
struct FakeStore {
    run: Mutex<Option<RunSlot>>,
    claimed: Mutex<HashSet<i64>>,
    claims: AtomicUsize,
    recorded: Mutex<Vec<SlotOutcome>>,
    checkins: Mutex<Vec<(f64, String)>>,
}

#[async_trait]
impl RunStore for FakeStore {
    async fn load_run(&self, _id: &str) -> Result<Option<RunSlot>, String> {
        Ok(lock(&self.run).clone())
    }

    async fn claim_slot(&self, _id: &str, slot: i64) -> Result<bool, String> {
        self.claims.fetch_add(1, Ordering::SeqCst);
        Ok(lock(&self.claimed).insert(slot))
    }

    async fn record(&self, _run: &RunSlot, outcome: &SlotOutcome) -> Result<(), String> {
        if let (Some(value), Some(source)) = (outcome.value, outcome.checkin_source) {
            lock(&self.checkins).push((value, source.to_string()));
        }
        lock(&self.recorded).push(outcome.clone());
        Ok(())
    }
}

struct FakeWork {
    outcome: WorkOutcome,
    delay: Duration,
    calls: AtomicUsize,
}

impl FakeWork {
    fn new(outcome: WorkOutcome) -> Self {
        Self {
            outcome,
            delay: Duration::ZERO,
            calls: AtomicUsize::new(0),
        }
    }

    fn slow(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }
}

#[async_trait]
impl RunWork for FakeWork {
    async fn execute_program(&self, _program: &super::run_policy::ProgramRef) -> WorkOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        self.outcome.clone()
    }

    async fn resolve_metric_source(&self) -> WorkOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.outcome.clone()
    }
}

fn real_run() -> RunSlot {
    RunSlot {
        id: "run-1".to_string(),
        status: "running".to_string(),
        mode: RunMode::Real,
        program_ref: parse_program_ref("tool:restock").ok(),
        auto_check_in: true,
        interval_seconds: 60,
        timeout_seconds: 1,
        step_value: 1.0,
        last_value: Some(0.0),
        current_value: Some(0.0),
        target_value: Some(100.0),
        key_result_id: Some(Uuid::new_v4()),
        user_id: Uuid::new_v4(),
        org_id: Some(Uuid::new_v4()),
        branch_id: Some(Uuid::new_v4()),
        bot_id: Some(Uuid::new_v4()),
        has_metric_source: false,
        checkpoints: 0,
        last_slot: None,
        schedule_mode: ScheduleMode::Interval,
        cron: None,
        cron_tz: "UTC".to_string(),
        failure_count: 0,
        max_failures: 3,
        created_at: Utc::now() - chrono::Duration::hours(1),
    }
}

fn demo_run() -> RunSlot {
    RunSlot {
        mode: RunMode::Demo,
        program_ref: None,
        target_value: Some(10.0),
        step_value: 3.0,
        ..real_run()
    }
}

fn store_with(run: RunSlot) -> FakeStore {
    let store = FakeStore::default();
    *lock(&store.run) = Some(run);
    store
}

async fn tick(store: &FakeStore, work: &FakeWork, demo: bool) -> SlotReport {
    execute_slot(store, work, "run-1", Utc::now(), demo)
        .await
        .unwrap_or_else(|error| panic!("engine refused: {error}"))
}

#[tokio::test]
async fn demo_off_does_not_simulate_and_leaves_the_kr_alone() {
    let store = store_with(demo_run());
    let work = FakeWork::new(WorkOutcome::success("unused".to_string(), None));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "failed");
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
    assert_eq!(lock(&store.checkins).as_slice(), &[(3.0, "demo".to_string())]);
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
    assert_eq!(outcome.status, "failed");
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
    assert_eq!(outcome.status, "failed");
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
    assert_eq!(outcome.status, "failed");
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
    assert_eq!(work.calls.load(Ordering::SeqCst), 1, "only the first tick ran");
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
    assert_eq!(outcome.status, "failed", "below the limit the run retries");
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
    let work = FakeWork::new(WorkOutcome::failure(
        REASON_RUN_TIMEOUT,
        String::new(),
    ));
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
