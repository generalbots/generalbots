//! Shared fakes for the goal-run checkpoint engine tests (#3223, #3226).
//!
//! The fakes model the two guarantees the engine relies on: a slot can only be
//! claimed once (the ledger row is opened exactly once), and finishing a slot
//! that is already closed is a no-op. The ledger lives in the store, so a new
//! store instance still sees what the previous engine wrote.

use std::collections::HashSet;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::goal_schedule::ScheduleMode;
use super::run_ledger::{ledger_outcome, CheckpointEntry, LEDGER_INTERRUPTED, LEDGER_RUNNING};
use super::run_policy::{parse_program_ref, RunMode, REASON_INTERRUPTED};
use super::scoring::ScoringType;
use super::run_state::{
    execute_slot, RunSlot, RunStore, RunWork, SlotOutcome, SlotReport, WorkOutcome,
};

pub(super) fn lock<T>(cell: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match cell.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Ledger row as the fake persists it (started/finished, outcome, value).
#[derive(Debug, Clone)]
pub(super) struct LedgerRow {
    pub(super) run_id: String,
    pub(super) slot: i64,
    pub(super) started_at: DateTime<Utc>,
    pub(super) finished_at: Option<DateTime<Utc>>,
    pub(super) outcome: String,
    pub(super) reason: Option<String>,
    pub(super) value: Option<f64>,
    pub(super) checkin_source: Option<String>,
}

#[derive(Default)]
pub(super) struct FakeStore {
    pub(super) run: Mutex<Option<RunSlot>>,
    pub(super) claimed: Mutex<HashSet<i64>>,
    pub(super) claims: AtomicUsize,
    pub(super) recorded: Mutex<Vec<SlotOutcome>>,
    pub(super) checkins: Mutex<Vec<(f64, String)>>,
    pub(super) ledger: Arc<Mutex<Vec<LedgerRow>>>,
}

#[async_trait]
impl RunStore for FakeStore {
    async fn load_run(&self, _id: &str) -> Result<Option<RunSlot>, String> {
        Ok(lock(&self.run).clone())
    }

    async fn claim_slot(&self, id: &str, slot: i64) -> Result<bool, String> {
        self.claims.fetch_add(1, Ordering::SeqCst);
        if !lock(&self.claimed).insert(slot) {
            return Ok(false);
        }
        let started = Utc::now();
        let mut ledger = lock(&self.ledger);
        // A previous process died between claim and record: close its row the
        // way `begin_checkpoint` does in SQL.
        for row in ledger.iter_mut().filter(|row| row.finished_at.is_none()) {
            row.finished_at = Some(started);
            row.outcome = LEDGER_INTERRUPTED.to_string();
            row.reason = Some(REASON_INTERRUPTED.to_string());
        }
        ledger.push(LedgerRow {
            run_id: id.to_string(),
            slot,
            started_at: started,
            finished_at: None,
            outcome: LEDGER_RUNNING.to_string(),
            reason: None,
            value: None,
            checkin_source: None,
        });
        Ok(true)
    }

    async fn record(&self, run: &RunSlot, slot: i64, outcome: &SlotOutcome) -> Result<(), String> {
        let finished = {
            let mut ledger = lock(&self.ledger);
            match ledger
                .iter_mut()
                .find(|row| row.run_id == run.id && row.slot == slot && row.finished_at.is_none())
            {
                Some(row) => {
                    row.finished_at = Some(Utc::now());
                    row.outcome = ledger_outcome(outcome.failed, outcome.status).to_string();
                    row.reason = outcome.reason.clone();
                    row.value = outcome.value;
                    row.checkin_source = outcome.checkin_source.map(str::to_string);
                    true
                }
                None => false,
            }
        };
        if !finished {
            // Already recorded: no second row, no second check-in.
            return Ok(());
        }
        if let (Some(value), Some(source)) = (outcome.value, outcome.checkin_source) {
            lock(&self.checkins).push((value, source.to_string()));
        }
        lock(&self.recorded).push(outcome.clone());
        if let Some(current) = lock(&self.run).as_mut() {
            current.status = outcome.status.to_string();
            current.failure_count = outcome.failure_count.unwrap_or(current.failure_count);
            current.last_slot = Some(slot);
            current.checkpoints = current.checkpoints.saturating_add(1);
            if outcome.value.is_some() {
                current.last_value = outcome.value;
            }
        }
        Ok(())
    }

    async fn list_checkpoints(
        &self,
        run_id: &str,
        limit: i64,
    ) -> Result<Vec<CheckpointEntry>, String> {
        let mut rows: Vec<CheckpointEntry> = lock(&self.ledger)
            .iter()
            .filter(|row| row.run_id == run_id)
            .map(|row| CheckpointEntry {
                slot: row.slot,
                started_at: row.started_at,
                finished_at: row.finished_at,
                outcome: row.outcome.clone(),
                reason: row.reason.clone(),
                output: None,
                value: row.value,
                checkin_source: row.checkin_source.clone(),
                duration_ms: row
                    .finished_at
                    .map(|finished| (finished - row.started_at).num_milliseconds()),
            })
            .collect();
        rows.sort_by(|left, right| {
            right
                .started_at
                .cmp(&left.started_at)
                .then(right.slot.cmp(&left.slot))
        });
        rows.truncate(usize::try_from(limit.max(0)).unwrap_or(0));
        Ok(rows)
    }
}

pub(super) struct FakeWork {
    outcome: WorkOutcome,
    sequence: Mutex<Vec<WorkOutcome>>,
    delay: Duration,
    pub(super) calls: AtomicUsize,
}

impl FakeWork {
    pub(super) fn new(outcome: WorkOutcome) -> Self {
        Self {
            outcome,
            sequence: Mutex::new(Vec::new()),
            delay: Duration::ZERO,
            calls: AtomicUsize::new(0),
        }
    }

    /// One outcome per call, in order; the last one repeats.
    pub(super) fn sequence(outcomes: Vec<WorkOutcome>) -> Self {
        let outcome = match outcomes.first().cloned() {
            Some(outcome) => outcome,
            None => WorkOutcome::success(String::new(), None),
        };
        Self {
            outcome,
            sequence: Mutex::new(outcomes),
            delay: Duration::ZERO,
            calls: AtomicUsize::new(0),
        }
    }

    pub(super) fn slow(mut self, delay: Duration) -> Self {
        self.delay = delay;
        self
    }

    fn next_outcome(&self) -> WorkOutcome {
        let mut sequence = lock(&self.sequence);
        if sequence.is_empty() {
            return self.outcome.clone();
        }
        sequence.remove(0)
    }
}

#[async_trait]
impl RunWork for FakeWork {
    async fn execute_program(&self, _program: &super::run_policy::ProgramRef) -> WorkOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        self.next_outcome()
    }

    async fn resolve_metric_source(&self) -> WorkOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.next_outcome()
    }
}

pub(super) fn real_run() -> RunSlot {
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
        start_value: Some(0.0),
        target_value: Some(100.0),
        scoring_type: ScoringType::Linear,
        key_result_id: Some(Uuid::new_v4()),
        objective_id: Some(Uuid::new_v4()),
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

pub(super) fn demo_run() -> RunSlot {
    RunSlot {
        mode: RunMode::Demo,
        program_ref: None,
        target_value: Some(10.0),
        step_value: 3.0,
        ..real_run()
    }
}

pub(super) fn store_with(run: RunSlot) -> FakeStore {
    let store = FakeStore::default();
    *lock(&store.run) = Some(run);
    store
}

pub(super) async fn tick_at(
    store: &FakeStore,
    work: &FakeWork,
    now: DateTime<Utc>,
    demo: bool,
) -> SlotReport {
    match execute_slot(store, work, "run-1", now, demo).await {
        Ok(report) => report,
        Err(error) => panic!("engine refused: {error}"),
    }
}

pub(super) async fn tick(store: &FakeStore, work: &FakeWork, demo: bool) -> SlotReport {
    tick_at(store, work, Utc::now(), demo).await
}
