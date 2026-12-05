//! `RunStore` over PostgreSQL for goal runs (#3223).

use async_trait::async_trait;
use botanalytics::goals::{RunSlot, RunStore, SlotOutcome};
use botcore::shared::utils::DbPool;
use chrono::Utc;

/// Thin async wrapper over the synchronous botanalytics store: every query runs
/// on the blocking pool, so the checkpoint engine never blocks a runtime thread
/// on a database call.
pub(super) struct PgRunStore {
    pub(super) pool: DbPool,
}

impl PgRunStore {
    pub(super) fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl RunStore for PgRunStore {
    async fn load_run(&self, id: &str) -> Result<Option<RunSlot>, String> {
        let pool = self.pool.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|error| error.to_string())?;
            botanalytics::goals::load_run_slot(&mut conn, &id)
        })
        .await
        .map_err(|error| format!("goal run load task failed: {error}"))?
    }

    async fn claim_slot(&self, id: &str, slot: i64) -> Result<bool, String> {
        let pool = self.pool.clone();
        let id = id.to_string();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|error| error.to_string())?;
            botanalytics::goals::claim_run_slot(&mut conn, &id, slot, Utc::now())
        })
        .await
        .map_err(|error| format!("goal run slot claim task failed: {error}"))?
    }

    async fn record(&self, run: &RunSlot, slot: i64, outcome: &SlotOutcome) -> Result<(), String> {
        let pool = self.pool.clone();
        let run = run.clone();
        let outcome = outcome.clone();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|error| error.to_string())?;
            botanalytics::goals::record_run_slot(&mut conn, &run, slot, &outcome)
        })
        .await
        .map_err(|error| format!("goal run record task failed: {error}"))?
    }

    async fn list_checkpoints(
        &self,
        run_id: &str,
        limit: i64,
    ) -> Result<Vec<botanalytics::goals::CheckpointEntry>, String> {
        let pool = self.pool.clone();
        let run_id = run_id.to_string();
        tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().map_err(|error| error.to_string())?;
            botanalytics::goals::run_checkpoints(&mut conn, &run_id, limit)
        })
        .await
        .map_err(|error| format!("goal run checkpoints task failed: {error}"))?
    }
}
