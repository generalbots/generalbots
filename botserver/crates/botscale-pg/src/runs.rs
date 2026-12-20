//! PostgreSQL durable Vibe/agent run and terminal output adapter (#4566).

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text};

use botcontracts::run::{DurableRun, RunEventRecord, RunState, TerminalChunk, TerminalResume};

use crate::{begin, commit, pool_get, rollback, PgPool};

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct RunRow {
    #[diesel(sql_type = Text)]
    run_id: String,
    #[diesel(sql_type = Text)]
    tenant_id: String,
    #[diesel(sql_type = Text)]
    project_id: String,
    #[diesel(sql_type = Text)]
    environment: String,
    #[diesel(sql_type = Text)]
    state: String,
    #[diesel(sql_type = Nullable<Text>)]
    executor_owner: Option<String>,
    #[diesel(sql_type = BigInt)]
    executor_generation: i64,
    #[diesel(sql_type = Text)]
    idempotency_key: String,
    #[diesel(sql_type = BigInt)]
    last_sequence: i64,
    #[diesel(sql_type = Nullable<Text>)]
    outcome: Option<String>,
    #[diesel(sql_type = BigInt)]
    updated_at_ms: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct EventRow {
    #[diesel(sql_type = Text)]
    event_id: String,
    #[diesel(sql_type = Text)]
    run_id: String,
    #[diesel(sql_type = BigInt)]
    sequence: i64,
    #[diesel(sql_type = Text)]
    event_type: String,
    #[diesel(sql_type = Text)]
    payload: String,
    #[diesel(sql_type = BigInt)]
    created_at_ms: i64,
}

#[derive(QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct TerminalRow {
    #[diesel(sql_type = Text)]
    session_id: String,
    #[diesel(sql_type = BigInt)]
    offset: i64,
    #[diesel(sql_type = Text)]
    data: String,
    #[diesel(sql_type = BigInt)]
    created_at_ms: i64,
}

fn parse_run_state(value: &str) -> RunState {
    match value {
        "running" => RunState::Running,
        "awaiting_approval" => RunState::AwaitingApproval,
        "succeeded" => RunState::Succeeded,
        "failed" => RunState::Failed,
        "cancelled" => RunState::Cancelled,
        "outcome_unknown" => RunState::OutcomeUnknown,
        _ => RunState::Pending,
    }
}

fn run_state_text(state: RunState) -> &'static str {
    match state {
        RunState::Pending => "pending",
        RunState::Running => "running",
        RunState::AwaitingApproval => "awaiting_approval",
        RunState::Succeeded => "succeeded",
        RunState::Failed => "failed",
        RunState::Cancelled => "cancelled",
        RunState::OutcomeUnknown => "outcome_unknown",
    }
}

impl RunRow {
    fn into_run(self) -> DurableRun {
        DurableRun {
            run_id: self.run_id,
            tenant_id: self.tenant_id,
            project_id: self.project_id,
            environment: self.environment,
            state: parse_run_state(&self.state),
            executor_owner: self.executor_owner,
            executor_generation: u64::try_from(self.executor_generation).unwrap_or(0),
            idempotency_key: self.idempotency_key,
            last_sequence: u64::try_from(self.last_sequence).unwrap_or(0),
            outcome: self.outcome,
            updated_at_ms: self.updated_at_ms,
        }
    }
}

impl EventRow {
    fn into_event(self) -> RunEventRecord {
        RunEventRecord {
            event_id: self.event_id,
            run_id: self.run_id,
            sequence: u64::try_from(self.sequence).unwrap_or(0),
            event_type: self.event_type,
            payload: self.payload,
            created_at_ms: self.created_at_ms,
        }
    }
}

#[derive(Clone)]
pub struct PgRunStore {
    pool: PgPool,
}

pub fn register_run_on_connection(
    conn: &mut PgConnection,
    run: &DurableRun,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO scale_runs \
         (run_id, tenant_id, project_id, environment, state, executor_owner, \
          executor_generation, idempotency_key, last_sequence, outcome, updated_at_ms) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
         ON CONFLICT (run_id) DO UPDATE SET \
           tenant_id = EXCLUDED.tenant_id, project_id = EXCLUDED.project_id, \
           environment = EXCLUDED.environment, state = EXCLUDED.state, \
           executor_owner = COALESCE(EXCLUDED.executor_owner, scale_runs.executor_owner), \
           executor_generation = GREATEST(scale_runs.executor_generation, EXCLUDED.executor_generation), \
           idempotency_key = EXCLUDED.idempotency_key, \
           last_sequence = GREATEST(scale_runs.last_sequence, EXCLUDED.last_sequence), \
           outcome = COALESCE(EXCLUDED.outcome, scale_runs.outcome), \
           updated_at_ms = EXCLUDED.updated_at_ms",
    )
    .bind::<Text, _>(&run.run_id)
    .bind::<Text, _>(&run.tenant_id)
    .bind::<Text, _>(&run.project_id)
    .bind::<Text, _>(&run.environment)
    .bind::<Text, _>(run_state_text(run.state))
    .bind::<Nullable<Text>, _>(run.executor_owner.clone())
    .bind::<BigInt, _>(i64::try_from(run.executor_generation).unwrap_or(0))
    .bind::<Text, _>(&run.idempotency_key)
    .bind::<BigInt, _>(i64::try_from(run.last_sequence).unwrap_or(0))
    .bind::<Nullable<Text>, _>(run.outcome.clone())
    .bind::<BigInt, _>(run.updated_at_ms)
    .execute(conn)
    .map(|_| ())
    .map_err(|error| format!("scale run register failed: {error}"))
}

pub fn append_event_on_connection(
    conn: &mut PgConnection,
    run_id: &str,
    event_id: &str,
    event_type: &str,
    payload: &str,
    now_ms: i64,
) -> Result<RunEventRecord, String> {
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1)::bigint)")
        .bind::<Text, _>(run_id)
        .execute(conn)
        .map_err(|error| format!("scale run lock failed: {error}"))?;
    let existing = diesel::sql_query(
        "SELECT event_id, run_id, sequence, event_type, payload, created_at_ms \
         FROM scale_run_events WHERE event_id = $1",
    )
    .bind::<Text, _>(event_id)
    .get_result::<EventRow>(conn);
    if let Ok(row) = existing {
        return Ok(row.into_event());
    }
    let run = diesel::sql_query(
        "SELECT run_id, tenant_id, project_id, environment, state, executor_owner, \
                executor_generation, idempotency_key, last_sequence, outcome, updated_at_ms \
         FROM scale_runs WHERE run_id = $1 FOR UPDATE",
    )
    .bind::<Text, _>(run_id)
    .get_result::<RunRow>(conn)
    .map_err(|error| format!("scale run event run lookup failed: {error}"))?
    .into_run();
    if run.state.is_terminal() {
        return Err("terminal run cannot append events".to_string());
    }
    let sequence = run.last_sequence + 1;
    let row = diesel::sql_query(
        "INSERT INTO scale_run_events \
         (event_id, run_id, sequence, event_type, payload, created_at_ms) \
         VALUES ($1, $2, $3, $4, $5, $6) \
         RETURNING event_id, run_id, sequence, event_type, payload, created_at_ms",
    )
    .bind::<Text, _>(event_id)
    .bind::<Text, _>(run_id)
    .bind::<BigInt, _>(i64::try_from(sequence).unwrap_or(i64::MAX))
    .bind::<Text, _>(event_type)
    .bind::<Text, _>(payload)
    .bind::<BigInt, _>(now_ms)
    .get_result::<EventRow>(conn)
    .map_err(|error| format!("scale run event insert failed: {error}"))?;
    let next_state = match event_type {
        "run.completed" => "succeeded",
        "run.failed" => "failed",
        "run.cancelled" => "cancelled",
        "run.outcome_unknown" => "outcome_unknown",
        _ => run_state_text(run.state),
    };
    diesel::sql_query(
        "UPDATE scale_runs SET last_sequence = $2, state = $3, updated_at_ms = $4 \
         WHERE run_id = $1",
    )
    .bind::<Text, _>(run_id)
    .bind::<BigInt, _>(i64::try_from(sequence).unwrap_or(i64::MAX))
    .bind::<Text, _>(next_state)
    .bind::<BigInt, _>(now_ms)
    .execute(conn)
    .map_err(|error| format!("scale run update failed: {error}"))?;
    Ok(row.into_event())
}

impl PgRunStore {
    #[must_use]
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn register_run(&self, run: &DurableRun) -> Result<(), String> {
        let mut conn = pool_get(&self.pool)?;
        register_run_on_connection(&mut conn, run)
    }

    /// Persist a run snapshot and its ordered event in one transaction. Used
    /// by the existing Vibe run store as a write-through additive path.
    pub fn record_run_snapshot(
        &self,
        run: &DurableRun,
        event_id: &str,
        event_type: &str,
        payload: &str,
        now_ms: i64,
    ) -> Result<RunEventRecord, String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        let result = (|| -> Result<RunEventRecord, String> {
            if run.state.is_terminal() {
                let mut live = run.clone();
                live.state = RunState::Running;
                register_run_on_connection(&mut conn, &live)?;
                let event = append_event_on_connection(
                    &mut conn, &run.run_id, event_id, event_type, payload, now_ms,
                )?;
                register_run_on_connection(&mut conn, run)?;
                Ok(event)
            } else {
                register_run_on_connection(&mut conn, run)?;
                append_event_on_connection(
                    &mut conn, &run.run_id, event_id, event_type, payload, now_ms,
                )
            }
        })();
        match result {
            Ok(event) => {
                commit(&mut conn)?;
                Ok(event)
            }
            Err(error) => {
                rollback(&mut conn);
                Err(error)
            }
        }
    }

    pub fn run(&self, run_id: &str) -> Result<Option<DurableRun>, String> {
        let mut conn = pool_get(&self.pool)?;
        let row = diesel::sql_query(
            "SELECT run_id, tenant_id, project_id, environment, state, executor_owner, \
                    executor_generation, idempotency_key, last_sequence, outcome, updated_at_ms \
             FROM scale_runs WHERE run_id = $1",
        )
        .bind::<Text, _>(run_id)
        .get_result::<RunRow>(&mut conn);
        match row {
            Ok(row) => Ok(Some(row.into_run())),
            Err(diesel::result::Error::NotFound) => Ok(None),
            Err(error) => Err(format!("scale run lookup failed: {error}")),
        }
    }

    /// Append a gap-free run event with an advisory lock per run, updating the
    /// run state transactionally. Duplicate event IDs are idempotent.
    pub fn append_event(
        &self,
        run_id: &str,
        event_id: &str,
        event_type: &str,
        payload: &str,
        now_ms: i64,
    ) -> Result<RunEventRecord, String> {
        let mut conn = pool_get(&self.pool)?;
        begin(&mut conn)?;
        match append_event_on_connection(
            &mut conn, run_id, event_id, event_type, payload, now_ms,
        ) {
            Ok(event) => {
                commit(&mut conn)?;
                Ok(event)
            }
            Err(error) => {
                rollback(&mut conn);
                Err(error)
            }
        }
    }

    pub fn resume_events(
        &self,
        tenant_id: &str,
        run_id: &str,
        after_sequence: u64,
        limit: usize,
    ) -> Result<Vec<RunEventRecord>, String> {
        let run = self
            .run(run_id)?
            .ok_or_else(|| "unknown run".to_string())?;
        if run.tenant_id.as_str() != tenant_id {
            return Err("forbidden".to_string());
        }
        let mut conn = pool_get(&self.pool)?;
        let rows = diesel::sql_query(
            "SELECT event_id, run_id, sequence, event_type, payload, created_at_ms \
             FROM scale_run_events \
             WHERE run_id = $1 AND sequence > $2 \
             ORDER BY sequence ASC LIMIT $3",
        )
        .bind::<Text, _>(run_id)
        .bind::<BigInt, _>(i64::try_from(after_sequence).unwrap_or(i64::MAX))
        .bind::<BigInt, _>(i64::try_from(limit.max(1)).unwrap_or(i64::MAX))
        .load::<EventRow>(&mut conn)
        .map_err(|error| format!("scale run resume failed: {error}"))?;
        Ok(rows.into_iter().map(EventRow::into_event).collect())
    }

    pub fn append_terminal_chunk(
        &self,
        session_id: &str,
        offset: u64,
        data: &str,
        now_ms: i64,
    ) -> Result<TerminalChunk, String> {
        let mut conn = pool_get(&self.pool)?;
        diesel::sql_query(
            "INSERT INTO scale_terminal_chunks (session_id, \"offset\", data, created_at_ms) \
             VALUES ($1, $2, $3, $4) ON CONFLICT (session_id, \"offset\") DO NOTHING",
        )
        .bind::<Text, _>(session_id)
        .bind::<BigInt, _>(i64::try_from(offset).unwrap_or(i64::MAX))
        .bind::<Text, _>(data)
        .bind::<BigInt, _>(now_ms)
        .execute(&mut conn)
        .map_err(|error| format!("scale terminal insert failed: {error}"))?;
        Ok(TerminalChunk {
            session_id: session_id.to_string(),
            offset,
            data: data.to_string(),
            created_at_ms: now_ms,
        })
    }

    pub fn resume_terminal(
        &self,
        session_id: &str,
        requested_offset: u64,
    ) -> Result<TerminalResume, String> {
        let mut conn = pool_get(&self.pool)?;
        let rows = diesel::sql_query(
            "SELECT session_id, \"offset\", data, created_at_ms FROM scale_terminal_chunks \
             WHERE session_id = $1 AND \"offset\" >= $2 ORDER BY \"offset\" ASC",
        )
        .bind::<Text, _>(session_id)
        .bind::<BigInt, _>(i64::try_from(requested_offset).unwrap_or(i64::MAX))
        .load::<TerminalRow>(&mut conn)
        .map_err(|error| format!("scale terminal resume failed: {error}"))?;
        let oldest_available = rows
            .first()
            .map(|row| u64::try_from(row.offset).unwrap_or(0))
            .unwrap_or(requested_offset);
        let chunks: Vec<TerminalChunk> = rows
            .into_iter()
            .map(|row| TerminalChunk {
                session_id: row.session_id,
                offset: u64::try_from(row.offset).unwrap_or(0),
                data: row.data,
                created_at_ms: row.created_at_ms,
            })
            .collect();
        let next_offset = chunks
            .last()
            .map(|chunk| chunk.offset + chunk.data.len() as u64)
            .unwrap_or(0);
        Ok(TerminalResume {
            session_id: session_id.to_string(),
            requested_offset,
            oldest_offset: oldest_available,
            next_offset,
            chunks,
            gap: requested_offset < oldest_available,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_state_text_round_trips() {
        for state in [
            RunState::Pending,
            RunState::Running,
            RunState::AwaitingApproval,
            RunState::Succeeded,
            RunState::Failed,
            RunState::Cancelled,
            RunState::OutcomeUnknown,
        ] {
            assert_eq!(parse_run_state(run_state_text(state)), state);
        }
    }
}
