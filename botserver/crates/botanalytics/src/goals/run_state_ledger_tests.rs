//! Executed tests for the checkpoint ledger and the retry policy (#3226).

use std::sync::atomic::Ordering;

use chrono::Utc;

use super::run_ledger::{LEDGER_FAILED, LEDGER_INTERRUPTED, LEDGER_SUCCEEDED};
use super::run_policy::{slot_for, REASON_PROGRAM_FAILED};
use super::run_state::{RunSlot, RunStore, SlotReport, WorkOutcome};
use super::run_state_test_support::{
    lock, real_run, store_with, tick, tick_at, FakeStore, FakeWork,
};

const INTERVAL: u64 = 60;

#[tokio::test]
async fn a_duplicate_slot_writes_one_ledger_row_and_one_checkin() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 5}"#.to_string(), None));
    let now = Utc::now();
    assert!(matches!(
        tick_at(&store, &work, now, false).await,
        SlotReport::Recorded(_)
    ));
    let duplicate = tick_at(&store, &work, now, false).await;
    match duplicate {
        SlotReport::Skipped { reason, .. } => {
            assert_eq!(reason, super::run_policy::REASON_DUPLICATE_SLOT)
        }
        SlotReport::Recorded(_) | SlotReport::Failed(_) => {
            assert!(false, "a duplicate slot must be skipped")
        }
    }
    assert_eq!(lock(&store.ledger).len(), 1, "one ledger row per slot");
    assert_eq!(
        lock(&store.checkins).len(),
        1,
        "a duplicate writes no check-in"
    );
    assert_eq!(work.calls.load(Ordering::SeqCst), 1, "work ran once");
}

#[tokio::test]
async fn a_failed_slot_retries_and_the_later_success_writes_the_checkin() {
    let store = store_with(real_run());
    let work = FakeWork::sequence(vec![
        WorkOutcome::failure(REASON_PROGRAM_FAILED, "supplier 500".to_string()),
        WorkOutcome::success(r#"{"value": 12}"#.to_string(), None),
    ]);
    let now = Utc::now();
    let first = tick_at(&store, &work, now, false).await;
    let first_outcome = first.outcome().cloned().unwrap_or_default();
    assert_eq!(
        first_outcome.status, "running",
        "a failure below the budget retries"
    );
    assert_eq!(first_outcome.failure_count, Some(1));
    assert!(
        lock(&store.checkins).is_empty(),
        "a failed retry never moves the KR"
    );

    let later = now + chrono::Duration::seconds(INTERVAL as i64 + 1);
    let second = tick_at(&store, &work, later, false).await;
    let second_outcome = second.outcome().cloned().unwrap_or_default();
    assert!(matches!(second, SlotReport::Recorded(_)));
    assert_eq!(
        second_outcome.failure_count,
        Some(0),
        "a success resets the streak"
    );
    assert_eq!(lock(&store.checkins).len(), 1);

    let ledger = lock(&store.ledger);
    assert_eq!(ledger.len(), 2, "one row per attempted slot");
    assert_eq!(ledger[0].outcome, LEDGER_FAILED);
    assert_eq!(ledger[1].outcome, LEDGER_SUCCEEDED);
    assert_eq!(ledger[1].value, Some(12.0));
    assert!(ledger[1].finished_at.is_some());
}

#[tokio::test]
async fn a_failed_retry_never_advances_the_key_result() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::failure(
        REASON_PROGRAM_FAILED,
        "supplier 500".to_string(),
    ));
    let now = Utc::now();
    let report = tick_at(&store, &work, now, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert!(outcome.failed);
    assert!(outcome.value.is_none());
    assert!(lock(&store.checkins).is_empty());
    let ledger = lock(&store.ledger);
    assert_eq!(ledger.len(), 1);
    assert_eq!(ledger[0].outcome, LEDGER_FAILED);
    assert!(
        ledger[0].value.is_none(),
        "a failed attempt records no value"
    );
    let run = match lock(&store.run).as_ref() {
        Some(run) => run.clone(),
        None => real_run(),
    };
    assert_eq!(run.last_value, Some(0.0), "the key result keeps its value");
}

#[tokio::test]
async fn a_value_less_success_is_ledgered_but_writes_no_checkin() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::success(
        "done, nothing numeric".to_string(),
        None,
    ));
    let report = tick(&store, &work, false).await;
    let outcome = report.outcome().cloned().unwrap_or_default();
    assert_eq!(outcome.status, "running");
    assert_eq!(outcome.value, None);
    assert!(outcome.checkin_source.is_none());
    assert!(lock(&store.checkins).is_empty());
    let ledger = lock(&store.ledger);
    assert_eq!(ledger[0].outcome, LEDGER_SUCCEEDED);
    assert!(ledger[0].value.is_none());
}

#[tokio::test]
async fn the_ledger_survives_a_process_restart() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 9}"#.to_string(), None));
    let now = Utc::now();
    tick_at(&store, &work, now, false).await;

    // A new process has no memory of the old engine; the ledger is read back
    // from the store it shares with the database.
    let restarted = FakeStore {
        ledger: store.ledger.clone(),
        ..Default::default()
    };
    let rows = restarted
        .list_checkpoints("run-1", 50)
        .await
        .unwrap_or_default();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].slot, slot_for(now.timestamp(), INTERVAL));
    assert_eq!(rows[0].outcome, LEDGER_SUCCEEDED);
    assert_eq!(rows[0].value, Some(9.0));
    assert!(rows[0].finished_at.is_some());
    assert!(rows[0].recorded_a_value());
}

#[tokio::test]
async fn a_skipped_cron_occurrence_writes_no_second_ledger_row() {
    let created = match chrono::DateTime::parse_from_rfc3339("2026-12-05T12:32:30Z") {
        Ok(value) => value.with_timezone(&Utc),
        Err(_) => Utc::now(),
    };
    let first_tick = match chrono::DateTime::parse_from_rfc3339("2026-12-05T12:33:10Z") {
        Ok(value) => value.with_timezone(&Utc),
        Err(_) => Utc::now(),
    };
    let store = store_with(RunSlot {
        schedule_mode: super::goal_schedule::ScheduleMode::Cron,
        cron: Some("* * * * *".to_string()),
        cron_tz: "UTC".to_string(),
        created_at: created,
        ..real_run()
    });
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 1}"#.to_string(), None));
    assert!(matches!(
        tick_at(&store, &work, first_tick, false).await,
        SlotReport::Recorded(_)
    ));
    let same_occurrence = tick_at(
        &store,
        &work,
        first_tick + chrono::Duration::seconds(10),
        false,
    )
    .await;
    match same_occurrence {
        SlotReport::Skipped { reason, .. } => {
            assert_eq!(reason, super::run_policy::REASON_DUPLICATE_SLOT)
        }
        SlotReport::Recorded(_) | SlotReport::Failed(_) => {
            assert!(false, "the same cron occurrence must be skipped")
        }
    }
    assert_eq!(lock(&store.ledger).len(), 1, "a skipped slot writes no row");
    assert_eq!(lock(&store.checkins).len(), 1);
}

#[tokio::test]
async fn a_row_left_open_by_a_crash_is_closed_as_interrupted() {
    let store = store_with(real_run());
    let work = FakeWork::new(WorkOutcome::success(r#"{"value": 3}"#.to_string(), None));
    let now = Utc::now();
    let crashed_slot = slot_for(now.timestamp(), INTERVAL);
    assert!(matches!(
        store.claim_slot("run-1", crashed_slot).await,
        Ok(true)
    ));

    let later = now + chrono::Duration::seconds(INTERVAL as i64 + 1);
    tick_at(&store, &work, later, false).await;

    let ledger = lock(&store.ledger);
    let interrupted = ledger.iter().find(|row| row.slot == crashed_slot);
    assert!(interrupted.is_some(), "the crash slot keeps a ledger row");
    if let Some(row) = interrupted {
        assert_eq!(row.outcome, LEDGER_INTERRUPTED);
        assert_eq!(
            row.reason.as_deref(),
            Some(super::run_policy::REASON_INTERRUPTED)
        );
        assert!(row.finished_at.is_some());
    }
}
