//! PostgreSQL side of the checkpoint ledger (#3226).
//!
//! A slot is opened when it is claimed (`begin_checkpoint`) and finished when
//! the attempt is recorded (`finish_checkpoint`). Opening also closes any row
//! the previous process left open, so a crash is visible as one `interrupted`
//! row instead of a stuck `running` one.
//!
//! `finish_checkpoint` only updates a row that is still open and returns
//! `false` otherwise. The caller treats `false` as "already recorded" and
//! writes no check-in, which is the duplicate-slot guarantee at the row level
//! (the unique index is the backstop).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use diesel::sql_types::{BigInt, Double, Nullable, Text, Timestamptz};
use uuid::Uuid;

use super::activity::{build_activity_record, ActivityContext, ActivityDraft, OkrActivityType};
use super::run_ledger::{ledger_outcome, CheckpointEntry};
use super::run_policy::{truncate_output, REASON_INTERRUPTED};
use super::run_state::{RunSlot, SlotOutcome};
use crate::schema::okr_activity_log;

/// Output kept in the activity feed. The ledger keeps the longer excerpt.
const ACTIVITY_OUTPUT_CHARS: usize = 200;

/// Closes a row abandoned by a previous process and opens `slot`.
pub(crate) fn begin_checkpoint(
    conn: &mut PgConnection,
    run_id: Uuid,
    slot: i64,
    now: DateTime<Utc>,
) -> Result<(), diesel::result::Error> {
    diesel::sql_query(
        "UPDATE goal_run_checkpoints \
            SET finished_at = $2, outcome = 'interrupted', reason = $3 \
          WHERE run_id = $1 AND finished_at IS NULL",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Timestamptz, _>(now)
    .bind::<Text, _>(REASON_INTERRUPTED)
    .execute(conn)?;
    diesel::sql_query(
        "INSERT INTO goal_run_checkpoints (run_id, slot, started_at, outcome) \
         VALUES ($1, $2, $3, 'running') ON CONFLICT (run_id, slot) DO NOTHING",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<BigInt, _>(slot)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map(|_| ())
}

/// Finishes the open ledger row of `slot`. `Ok(None)` means the slot was
/// already finished (or never opened): the caller must not write a check-in.
pub(crate) fn finish_checkpoint(
    conn: &mut PgConnection,
    run_id: &str,
    slot: i64,
    outcome: &SlotOutcome,
) -> Result<Option<i64>, diesel::result::Error> {
    #[derive(Debug, QueryableByName)]
    struct FinishedRow {
        #[diesel(sql_type = Nullable<BigInt>)]
        duration_ms: Option<i64>,
    }
    diesel::sql_query(
        "UPDATE goal_run_checkpoints \
            SET finished_at = NOW(), outcome = $3, reason = $4, output = $5, \
                value = $6, checkin_source = $7, \
                duration_ms = GREATEST(0, (EXTRACT(EPOCH FROM (NOW() - started_at)) * 1000)::bigint) \
          WHERE run_id = $1::uuid AND slot = $2 AND finished_at IS NULL \
          RETURNING duration_ms",
    )
    .bind::<Text, _>(run_id)
    .bind::<BigInt, _>(slot)
    .bind::<Text, _>(ledger_outcome(outcome.failed, outcome.status))
    .bind::<Nullable<Text>, _>(outcome.reason.clone())
    .bind::<Nullable<Text>, _>(outcome.output.clone())
    .bind::<Nullable<Double>, _>(outcome.value)
    .bind::<Nullable<Text>, _>(outcome.checkin_source)
    .get_result::<FinishedRow>(conn)
    .optional()
    .map(|row| row.and_then(|row| row.duration_ms))
}

/// Appends the system-actor activity entry the epic's audit feed reads (#3221).
/// The ledger keeps the full excerpt; the feed keeps a short one.
pub(crate) fn note_checkpoint(
    conn: &mut PgConnection,
    run: &RunSlot,
    slot: i64,
    outcome: &SlotOutcome,
    duration_ms: Option<i64>,
) -> Result<(), diesel::result::Error> {
    let (Some(org), Some(branch), Some(bot)) = (run.org_id, run.branch_id, run.bot_id) else {
        return Ok(());
    };
    let mut draft = ActivityDraft::new(
        ActivityContext::new(org, bot, branch, run.user_id),
        OkrActivityType::GoalRunAutoRun,
    )
    .metadata(serde_json::json!({
        "actor": "system",
        "run_id": run.id.clone(),
        "slot": slot,
        "outcome": ledger_outcome(outcome.failed, outcome.status),
        "reason": outcome.reason.clone(),
        "duration_ms": duration_ms,
        "checkin_source": outcome.checkin_source,
        "output_excerpt": truncate_output(&outcome.output, ACTIVITY_OUTPUT_CHARS),
    }));
    if let Some(key_result) = run.key_result_id {
        draft = draft.key_result(key_result);
    }
    if let Some(objective) = run.objective_id {
        draft = draft.objective(objective);
    }
    if let Some(previous) = run.last_value {
        draft = draft.old_value(serde_json::json!({ "value": previous }));
    }
    if let Some(value) = outcome.value {
        draft = draft.new_value(serde_json::json!({ "value": value }));
    }
    let record = build_activity_record(draft);
    diesel::insert_into(okr_activity_log::table)
        .values(&record)
        .execute(conn)
        .map(|_| ())
}

/// Ledger rows of one run, newest first.
pub fn load_checkpoints(
    conn: &mut PgConnection,
    run_id: &str,
    limit: i64,
) -> Result<Vec<CheckpointEntry>, String> {
    diesel::sql_query(
        "SELECT slot, started_at, finished_at, outcome, reason, output, \
                value::double precision AS value, checkin_source, duration_ms \
           FROM goal_run_checkpoints \
          WHERE run_id = $1::uuid \
          ORDER BY started_at DESC, slot DESC \
          LIMIT $2",
    )
    .bind::<Text, _>(run_id)
    .bind::<BigInt, _>(limit)
    .load::<CheckpointEntry>(conn)
    .map_err(|error| format!("goal run checkpoints load failed: {error}"))
}
