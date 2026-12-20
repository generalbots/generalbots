//! PostgreSQL persistence for Vibe runs (Issue #793).
//!
//! Executes the `VIBE_SCHEMA` DDL and stores runs in the `vibe_runs` table
//! so run state, tool-call history and metrics survive server restarts.
//! The in-memory run map in the API layer remains the authority for live
//! runs; this store is a write-through audit layer plus a query fallback.

use crate::types::{DbPool, VibeRun, VibeRunState};
use diesel::prelude::*;
use uuid::Uuid;

/// Non-terminal run states. After a restart no agent loop owns these runs, so
/// boot reconciliation (#2541) folds them into a terminal state. Kept as a
/// typed array so the SQL below and the pure predicate cannot drift apart
/// (guarded by `reconcile_sql_covers_every_live_state` in the tests).
pub const LIVE_RUN_STATES: [VibeRunState; 3] = [
    VibeRunState::Pending,
    VibeRunState::Running,
    VibeRunState::AwaitingApproval,
];

/// Terminal state written by boot reconciliation.
pub const RECONCILED_STATE: VibeRunState = VibeRunState::Failed;

/// Error stamped on a run interrupted by a restart.
pub const RECONCILED_ERROR: &str = "interrupted by server restart";

/// Boot reconciliation statement. Derived from the constants above; every
/// live state must appear in its `WHERE IN` clause and the target must be
/// `RECONCILED_STATE` (asserted by a unit test).
pub(crate) const RECONCILE_SQL: &str = "UPDATE vibe_runs \
     SET state = 'failed', \
         error = COALESCE(error, 'interrupted by server restart'), \
         completed_at = COALESCE(completed_at, NOW()), \
         updated_at = NOW() \
     WHERE state IN ('pending', 'running', 'awaiting_approval')";

/// Pure decision function for boot reconciliation. A run in a non-terminal
/// state is stale after a restart — its owning agent loop no longer exists —
/// and must be folded into [`RECONCILED_STATE`]. Terminal runs are untouched.
/// Being pure makes the "stale rows are cleared" contract unit-testable
/// without a live database (#2541).
pub fn boot_reconcile_target(state: VibeRunState) -> Option<VibeRunState> {
    LIVE_RUN_STATES.contains(&state).then_some(RECONCILED_STATE)
}

/// Executes the DDL from `types::VIBE_SCHEMA` against the pool (idempotent).
pub fn ensure_vibe_schema(pool: &DbPool) -> Result<(), String> {
    let mut conn = pool
        .get()
        .map_err(|e| format!("vibe schema: pool get failed: {e}"))?;
    for statement in crate::types::VIBE_SCHEMA
        .split(';')
        .filter(|s| !s.trim().is_empty())
    {
        diesel::sql_query(statement)
            .execute(&mut conn)
            .map_err(|e| format!("vibe schema statement failed: {e}"))?;
    }
    Ok(())
}

/// Write-through + read-back store for `vibe_runs`.
#[derive(Clone)]
pub struct VibeRunStore {
    pool: DbPool,
    #[cfg(test)]
    test_runs: crate::run_store_test_memory::RunStoreTestMemory,
}

#[cfg(not(test))]
fn scale_run_state(state: VibeRunState) -> botcontracts::run::RunState {
    match state {
        VibeRunState::Pending => botcontracts::run::RunState::Pending,
        VibeRunState::Running => botcontracts::run::RunState::Running,
        VibeRunState::AwaitingApproval => botcontracts::run::RunState::AwaitingApproval,
        VibeRunState::Completed => botcontracts::run::RunState::Succeeded,
        VibeRunState::Failed => botcontracts::run::RunState::Failed,
        VibeRunState::Cancelled => botcontracts::run::RunState::Cancelled,
    }
}

/// Additive durable projection into `scale_runs`/`scale_run_events` (#4566).
/// The legacy `vibe_runs` row remains the source for existing code paths; this
/// gives other replicas ordered run events and terminal states.
#[cfg(not(test))]
fn sync_scale_run(pool: &DbPool, run: &VibeRun) -> Result<(), String> {
    let now_ms = run.updated_at.timestamp_millis();
    let durable = botcontracts::run::DurableRun {
        run_id: run.run_id.to_string(),
        tenant_id: run.bot_id.to_string(),
        project_id: run
            .config
            .project_id
            .clone()
            .unwrap_or_else(|| run.session_id.to_string()),
        environment: run
            .config
            .pipeline_mode
            .clone()
            .unwrap_or_else(|| "development".to_string()),
        state: scale_run_state(run.state),
        executor_owner: Some(
            std::env::var("GB_REPLICA_ID").unwrap_or_else(|_| "local".to_string()),
        ),
        executor_generation: 1,
        idempotency_key: run.run_id.to_string(),
        last_sequence: 0,
        outcome: run.error.clone(),
        updated_at_ms: now_ms,
    };
    let event_type = match run.state {
        VibeRunState::Completed => "run.completed",
        VibeRunState::Failed => "run.failed",
        VibeRunState::Cancelled => "run.cancelled",
        _ => "run.snapshot",
    };
    let event_id = format!("{}:{}:{}", run.run_id, run.state, now_ms);
    let payload = serde_json::json!({
        "state": run.state.to_string(),
        "tool_calls": run.tool_calls.len(),
        "error": run.error.clone(),
    })
    .to_string();
    botscale_pg::runs::PgRunStore::new(pool.clone())
        .record_run_snapshot(&durable, &event_id, event_type, &payload, now_ms)
        .map(|_| ())
}

/// Deletes every persisted run (and its telemetry rows) owned by a Vibe
/// project, so the Knowledge Graph — which aggregates `vibe_runs` when no
/// project is selected (`snapshot_runs` — `api.rs`) — never renders ghost
/// nodes for a project that has been deleted. Telemetry is removed first
/// because `vibe_telemetry.run_id` is a NO ACTION FK to `vibe_runs`. Runs
/// that are still tracked in-memory by the live API keep working; they
/// disappear on the next restart (the in-memory map starts empty).
pub fn delete_runs_for_project(pool: &DbPool, project_id: Uuid) -> Result<usize, String> {
    let mut conn = pool
        .get()
        .map_err(|e| format!("run store: pool get failed: {e}"))?;
    let pid = project_id.to_string();
    diesel::sql_query(
        "DELETE FROM vibe_telemetry vt USING vibe_runs vr \
         WHERE vr.run_id = vt.run_id AND vr.config->>'project_id' = $1",
    )
    .bind::<diesel::sql_types::Text, _>(&pid)
    .execute(&mut conn)
    .map_err(|e| format!("run store: delete project telemetry: {e}"))?;
    diesel::sql_query("DELETE FROM vibe_runs WHERE config->>'project_id' = $1")
        .bind::<diesel::sql_types::Text, _>(&pid)
        .execute(&mut conn)
        .map_err(|e| format!("run store: delete project runs: {e}"))
}

impl VibeRunStore {
    pub fn new(pool: DbPool) -> Self {
        Self {
            pool,
            #[cfg(test)]
            test_runs: Default::default(),
        }
    }

    /// Inserts or updates a run row, keeping the JSONB columns in sync.
    pub fn save_run(&self, run: &VibeRun) -> Result<(), String> {
        #[cfg(test)]
        {
            return self.test_runs.save(run);
        }
        #[cfg(not(test))]
        {
        let mut conn = self
            .pool
            .get()
            .map_err(|e| format!("run store: pool get failed: {e}"))?;
        let config = serde_json::to_value(&run.config)
            .map_err(|e| format!("run store: config serialize: {e}"))?;
        let tool_calls = serde_json::to_value(&run.tool_calls)
            .map_err(|e| format!("run store: tool_calls serialize: {e}"))?;
        let skipped_tool_calls = serde_json::to_value(&run.skipped_tool_calls)
            .map_err(|e| format!("run store: skipped_tool_calls serialize: {e}"))?;
        let state = serde_json::to_string(&run.state)
            .map_err(|e| format!("run store: state serialize: {e}"))?;
        let state = state.trim_matches('"');
        diesel::sql_query(
            "INSERT INTO vibe_runs \
             (run_id, bot_id, session_id, user_id, state, use_case, config, intent, \
              tool_calls, skipped_tool_calls, created_at, updated_at, completed_at, error) \
             VALUES ($1, $2, $3, $4, $5::varchar, $6::varchar, $7, $8, $9, $10, $11, $12, $13, $14, $15) \
             ON CONFLICT (run_id) DO UPDATE SET \
               state = EXCLUDED.state, config = EXCLUDED.config, tool_calls = EXCLUDED.tool_calls, \
               skipped_tool_calls = EXCLUDED.skipped_tool_calls, \
               updated_at = EXCLUDED.updated_at, completed_at = EXCLUDED.completed_at, \
               error = EXCLUDED.error",
        )
        .bind::<diesel::sql_types::Uuid, _>(run.run_id)
        .bind::<diesel::sql_types::Uuid, _>(run.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(run.session_id)
        .bind::<diesel::sql_types::Uuid, _>(run.user_id)
        .bind::<diesel::sql_types::Text, _>(state)
        .bind::<diesel::sql_types::Text, _>(run.use_case.to_string())
        .bind::<diesel::sql_types::Jsonb, _>(config)
        .bind::<diesel::sql_types::Text, _>(&run.intent)
        .bind::<diesel::sql_types::Jsonb, _>(tool_calls)
        .bind::<diesel::sql_types::Jsonb, _>(skipped_tool_calls)
        .bind::<diesel::sql_types::Timestamptz, _>(run.created_at)
        .bind::<diesel::sql_types::Timestamptz, _>(run.updated_at)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(run.completed_at)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(run.error.clone())
        .execute(&mut conn)
        .map_err(|e| format!("run store: save failed: {e}"))?;
        drop(conn);
        if let Err(error) = sync_scale_run(&self.pool, run) {
            log::warn!("run store: scale run sync failed for {}: {error}", run.run_id);
        }
        Ok(())
        }
    }

    /// Loads a run by id, or `None` when no row exists.
    pub fn get_run(&self, run_id: uuid::Uuid) -> Option<VibeRun> {
        #[cfg(test)]
        {
            return self.test_runs.get(run_id);
        }
        #[cfg(not(test))]
        {
        let mut conn = self.pool.get().ok()?;
        let row = diesel::sql_query(
            "SELECT run_id, bot_id, session_id, user_id, state, use_case, \
                    config::text AS config, intent, tool_calls::text AS tool_calls, \
                    skipped_tool_calls::text AS skipped_tool_calls, \
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS created_at, \
                    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS updated_at, \
                    to_char(completed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS completed_at, \
                    error \
             FROM vibe_runs WHERE run_id = $1",
        )
        .bind::<diesel::sql_types::Uuid, _>(run_id)
        .get_result::<RunRow>(&mut conn)
        .map_err(|e| log::warn!("run store: get_run query failed for {run_id}: {e}"))
        .ok()?;
        row.to_vibe_run().ok()
        }
    }

    /// Marks every non-terminal run as failed on boot. After a restart the
    /// in-memory agent loop that owned those runs is gone, so leaving them in
    /// `pending`/`running`/`awaiting_approval` would strand them forever and
    /// the UI would keep showing "running" for a run that no longer exists
    /// (#2541). This is unconditional by design: boot implies the previous
    /// process is gone, so *no* live-state row can be legitimate — a strictly
    /// stronger guarantee than the "no 'running' run older than N minutes
    /// survives a restart" acceptance floor. The state set and target are the
    /// shared constants above, covered by `boot_reconcile_target` tests.
    /// Returns the number of runs recovered.
    pub fn recover_orphaned_runs(&self) -> usize {
        let mut conn = match self.pool.get() {
            Ok(conn) => conn,
            Err(_) => return 0,
        };
        diesel::sql_query(RECONCILE_SQL)
            .execute(&mut conn)
            .unwrap_or_else(|e| {
                log::warn!("run store: recover_orphaned_runs failed: {e}");
                0
            })
    }

    /// Lists stored runs, newest first, bounded by `limit`.
    pub fn list_runs(&self, limit: i64) -> Vec<VibeRun> {
        #[cfg(test)]
        {
            return self.test_runs.list(limit);
        }
        #[cfg(not(test))]
        {
        let mut conn = match self.pool.get() { Ok(conn) => conn, Err(_) => return Vec::new() };
        let rows = diesel::sql_query(
            "SELECT run_id, bot_id, session_id, user_id, state, use_case, \
                    config::text AS config, intent, tool_calls::text AS tool_calls, \
                    skipped_tool_calls::text AS skipped_tool_calls, \
                    to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS created_at, \
                    to_char(updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS updated_at, \
                    to_char(completed_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"') AS completed_at, \
                    error \
             FROM vibe_runs ORDER BY created_at DESC LIMIT $1",
        )
        .bind::<diesel::sql_types::BigInt, _>(limit)
        .load::<RunRow>(&mut conn)
        .unwrap_or_else(|e| {
            log::warn!("run store: list_runs query failed: {e}");
            Vec::new()
        });
        rows.iter().filter_map(|r| r.to_vibe_run().ok()).collect()
        }
    }
}

#[derive(diesel::QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
struct RunRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    run_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    session_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    user_id: uuid::Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    state: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    use_case: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    config: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    intent: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    tool_calls: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    skipped_tool_calls: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    created_at: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    updated_at: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    completed_at: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    error: Option<String>,
}

impl RunRow {
    fn to_vibe_run(&self) -> Result<VibeRun, String> {
        let config =
            serde_json::from_str::<crate::types::VibeRunConfig>(&self.config).map_err(|e| {
                log::warn!("run store: config parse failed: {e}");
                format!("run store: config parse: {e}")
            })?;
        let tool_calls: Vec<crate::types::VibeToolCall> = serde_json::from_str(&self.tool_calls)
            .map_err(|e| {
                log::warn!("run store: tool_calls parse failed: {e}");
                format!("run store: tool_calls parse: {e}")
            })?;
        let skipped_tool_calls: Vec<String> =
            serde_json::from_str(&self.skipped_tool_calls).unwrap_or_default();
        let state: VibeRunState =
            serde_json::from_str(&format!("\"{}\"", self.state)).map_err(|e| {
                log::warn!("run store: state parse failed: {e}");
                format!("run store: state parse: {e}")
            })?;
        let parse_ts = |s: &str| -> Result<chrono::DateTime<chrono::Utc>, String> {
            chrono::DateTime::parse_from_rfc3339(s)
                .map(|d| d.with_timezone(&chrono::Utc))
                .map_err(|e| {
                    log::warn!("run store: timestamp parse failed for {s:?}: {e}");
                    format!("run store: timestamp parse: {e}")
                })
        };
        Ok(VibeRun {
            run_id: self.run_id,
            bot_id: self.bot_id,
            session_id: self.session_id,
            user_id: self.user_id,
            state,
            use_case: crate::types::VibeUseCase::try_from_str(&self.use_case)
                .unwrap_or(crate::types::VibeUseCase::SoftwareDevelopment),
            config,
            intent: self.intent.clone(),
            tool_calls,
            created_at: parse_ts(&self.created_at)?,
            updated_at: parse_ts(&self.updated_at)?,
            completed_at: self.completed_at.as_deref().map(parse_ts).transpose()?,
            error: self.error.clone(),
            // The store schema predates the field; the live run carries it and
            // the harness reads it from memory.
            final_response: None,
            skipped_tool_calls,
            current_operation: None,
            waiting_condition: None,
        })
    }
}

/// Helper trait used to map stored text back to a use case.
impl crate::types::VibeUseCase {
    fn try_from_str(s: &str) -> Option<Self> {
        match s {
            "software_development" => Some(Self::SoftwareDevelopment),
            "customer_support" => Some(Self::CustomerSupport),
            "financial_analysis" => Some(Self::FinancialAnalysis),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{VibeRun, VibeRunConfig};

    #[test]
    fn row_round_trip_reconstructs_run() {
        let run = VibeRun::new(
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
            uuid::Uuid::nil(),
            "intent".to_string(),
            VibeRunConfig::default(),
        );
        let row = RunRow {
            run_id: run.run_id,
            bot_id: run.bot_id,
            session_id: run.session_id,
            user_id: run.user_id,
            state: "pending".to_string(),
            use_case: "software_development".to_string(),
            config: serde_json::to_string(&run.config).expect("config"),
            intent: run.intent.clone(),
            tool_calls: "[]".to_string(),
            skipped_tool_calls: "[\"file/replace\"]".to_string(),
            created_at: run.created_at.to_rfc3339(),
            updated_at: run.updated_at.to_rfc3339(),
            completed_at: run.completed_at.map(|t| t.to_rfc3339()),
            error: None,
        };
        let rebuilt = row.to_vibe_run().expect("rebuild");
        assert_eq!(rebuilt.run_id, run.run_id);
        assert_eq!(rebuilt.state, VibeRunState::Pending);
        assert_eq!(rebuilt.intent, "intent");
        assert!(rebuilt.tool_calls.is_empty());
        assert_eq!(rebuilt.skipped_tool_calls, vec!["file/replace".to_string()]);
    }

    #[test]
    fn use_case_round_trips() {
        assert_eq!(
            crate::types::VibeUseCase::try_from_str("financial_analysis"),
            Some(crate::types::VibeUseCase::FinancialAnalysis)
        );
        assert_eq!(crate::types::VibeUseCase::try_from_str("x"), None);
    }

    /// #2541 — only live-state rows are reconciled; terminal rows must never
    /// be rewritten by a restart (a completed run stays completed).
    #[test]
    fn boot_reconcile_targets_only_live_states() {
        assert_eq!(
            boot_reconcile_target(VibeRunState::Pending),
            Some(RECONCILED_STATE)
        );
        assert_eq!(
            boot_reconcile_target(VibeRunState::Running),
            Some(RECONCILED_STATE)
        );
        assert_eq!(
            boot_reconcile_target(VibeRunState::AwaitingApproval),
            Some(RECONCILED_STATE)
        );
        assert_eq!(boot_reconcile_target(VibeRunState::Completed), None);
        assert_eq!(boot_reconcile_target(VibeRunState::Failed), None);
        assert_eq!(boot_reconcile_target(VibeRunState::Cancelled), None);
    }

    /// #2541 — simulates the persisted snapshot read at boot: three orphaned
    /// live runs and three already-terminal runs. After reconciliation no
    /// `running`/`pending`/`awaiting_approval` row survives and terminal rows
    /// are untouched.
    #[test]
    fn stale_running_rows_are_cleared_on_boot() {
        let rows: [(&str, VibeRunState); 6] = [
            ("orphan-1", VibeRunState::Running),
            ("orphan-2", VibeRunState::Pending),
            ("orphan-3", VibeRunState::AwaitingApproval),
            ("done-1", VibeRunState::Completed),
            ("done-2", VibeRunState::Failed),
            ("done-3", VibeRunState::Cancelled),
        ];
        let cleared: Vec<&str> = rows
            .iter()
            .filter_map(|(id, state)| boot_reconcile_target(*state).map(|_| *id))
            .collect();
        assert_eq!(cleared, vec!["orphan-1", "orphan-2", "orphan-3"]);
        let preserved: Vec<&str> = rows
            .iter()
            .filter(|(_, state)| boot_reconcile_target(*state).is_none())
            .map(|(id, _)| *id)
            .collect();
        assert_eq!(preserved, vec!["done-1", "done-2", "done-3"]);
        assert!(!rows
            .iter()
            .any(|(_, state)| *state == VibeRunState::Running
                && boot_reconcile_target(*state).is_none()));
    }

    /// #2541 — keeps the boot SQL and the pure predicate in lockstep: every
    /// live state must appear in the `WHERE IN` clause, the target must be
    /// `failed`, and no terminal state may be swept up.
    #[test]
    fn reconcile_sql_covers_every_live_state() {
        for state in LIVE_RUN_STATES {
            assert!(
                RECONCILE_SQL.contains(&format!("'{state}'")),
                "boot SQL must reconcile {state}"
            );
        }
        assert!(RECONCILE_SQL.contains("'failed'"));
        assert!(RECONCILE_SQL.contains(RECONCILED_ERROR));
        assert!(!RECONCILE_SQL.contains("'completed'"));
        assert!(!RECONCILE_SQL.contains("'cancelled'"));
    }
}
