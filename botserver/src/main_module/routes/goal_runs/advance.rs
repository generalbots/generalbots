//! One goal-run checkpoint (#3223): wires the tested engine to the database
//! and to the bot's program tool runner.

use std::sync::Arc;

use botanalytics::goals::{demo_enabled, execute_slot, SlotReport};
use botcore::shared::state::AppState;
use botcore::shared::utils::DbPool;
use chrono::Utc;
use diesel::prelude::*;

use super::store::PgRunStore;
use super::types::{AgentContextRow, RunRow, RUN_COLUMNS, RUN_FROM};
use super::work::BotRunWork;

/// Runs one checkpoint of `id`. The engine is I/O-free; this function only
/// supplies the PostgreSQL store and the bot program executor.
pub(super) async fn run_slot(state: &Arc<AppState>, id: &str) -> Result<SlotReport, String> {
    let store = PgRunStore::new(state.conn.clone());
    let work = BotRunWork::new(state.clone(), id.to_string());
    execute_slot(&store, &work, id, Utc::now(), demo_enabled()).await
}

/// Full run row for the API response.
pub(super) fn load_run(
    conn: &mut diesel::PgConnection,
    id: &str,
) -> Result<RunRow, diesel::result::Error> {
    diesel::sql_query(format!("{RUN_COLUMNS}{RUN_FROM} WHERE r.id = $1::uuid"))
        .bind::<diesel::sql_types::Text, _>(id)
        .get_result::<RunRow>(conn)
}

/// Current value and target for the demo checkpoint prompt, read in one query.
/// Only demo runs reach the model: a real run's step is never model-chosen.
pub(super) fn agent_context(pool: &DbPool, id: &str) -> Option<(f64, f64)> {
    let mut conn = pool.get().ok()?;
    let row = diesel::sql_query(
        "SELECT COALESCE(r.last_value, k.current_value)::double precision AS current, \
                k.target_value::double precision AS target \
         FROM goal_runs r JOIN okr_key_results k ON k.id = r.key_result_id \
         WHERE r.id = $1::uuid AND r.mode = 'demo'",
    )
    .bind::<diesel::sql_types::Text, _>(id)
    .get_result::<AgentContextRow>(&mut conn)
    .ok()?;
    Some((row.current, row.target))
}

/// Stores the model-chosen demo step. A real run ignores `step_value`, so the
/// update is restricted to demo rows.
pub(super) fn set_agent_step(pool: &DbPool, id: &str, step: f64) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| error.to_string())?;
    diesel::sql_query("UPDATE goal_runs SET step_value = $2 WHERE id = $1::uuid AND mode = 'demo'")
        .bind::<diesel::sql_types::Text, _>(id)
        .bind::<diesel::sql_types::Double, _>(step)
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|error| error.to_string())
}
