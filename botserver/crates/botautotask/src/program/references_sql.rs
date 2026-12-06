//! #3224 — the run ledger's answer to "may this program be deleted?".
//!
//! A program is referenced by every `goal_runs` row whose `program_ref` is
//! `tool:<name>` for a key result of the same bot. The goal being deleted is
//! excluded: its runs are deleted with it, and counting them would keep every
//! file forever.
//!
//! Runs are joined to `okr_key_results` for the bot scope, exactly like the run
//! context loader (`routes/goal_runs/work.rs`), so a foreign bot can never vote
//! on this bot's file.

use uuid::Uuid;

use super::removal::ProgramReferences;
use super::ProgramName;
use crate::types::DbPool;

/// [`ProgramReferences`] backed by `goal_runs` / `okr_key_results`.
pub struct RunProgramReferences {
    pool: DbPool,
}

impl RunProgramReferences {
    #[must_use]
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

impl ProgramReferences for RunProgramReferences {
    fn referencing_objectives(
        &self,
        bot_id: Uuid,
        name: &ProgramName,
        excluding_objective: Uuid,
    ) -> Result<Vec<Uuid>, String> {
        use diesel::prelude::*;
        use diesel::sql_types::{Text, Uuid as SqlUuid};

        #[derive(Debug, diesel::QueryableByName)]
        struct ObjectiveRow {
            #[diesel(sql_type = SqlUuid)]
            objective_id: Uuid,
        }

        let mut conn = self.pool.get().map_err(|e| format!("pool: {e}"))?;
        let rows = diesel::sql_query(
            "SELECT DISTINCT r.objective_id \
               FROM goal_runs r \
               JOIN okr_key_results k ON k.id = r.key_result_id \
              WHERE k.bot_id = $1::uuid \
                AND r.program_ref = $2 \
                AND r.objective_id <> $3::uuid",
        )
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(name.program_ref())
        .bind::<SqlUuid, _>(excluding_objective)
        .load::<ObjectiveRow>(&mut conn)
        .map_err(|e| format!("reference count: {e}"))?;
        Ok(rows.into_iter().map(|row| row.objective_id).collect())
    }
}
