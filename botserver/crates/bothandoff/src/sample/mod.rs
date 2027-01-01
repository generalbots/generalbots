//! Deterministic, idempotent Handoff sample fixture (#4745).
//!
//! The dedicated sample branch receives the full demo surface: waiting and
//! active handoffs, linked chat sessions with encrypted message history,
//! agents, a transfer event, resolved transcripts and CSAT ratings.
//! Only the dedicated sample branch and demo identities may host these rows.

mod data;
mod seed;

use diesel::sql_types::Uuid as SqlUuid;
use diesel::{Connection, OptionalExtension, QueryableByName, RunQueryDsl};
use serde::Serialize;
use uuid::Uuid;

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
/// Sample bot bound to the sample branch.
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
/// Primary demo user of the sample tenant.
pub const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);

/// Deterministic fixture UUID in the same namespace as the botsampledata packs.
pub fn sample_row_id(branch: Uuid, module: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:{module}:{key}").as_bytes(),
    )
}

/// The workspace bot and existing user that host the fixture chat sessions.
#[derive(Debug, Clone, Copy)]
pub struct BranchContext {
    pub bot_id: Uuid,
    pub user_id: Uuid,
}

/// Counts returned by `seed_fixture_for_branch`; a rerun reports zero inserted.
#[derive(Debug, Default, Serialize)]
pub struct SeedOutcome {
    pub branch_id: String,
    pub agents_inserted: usize,
    pub queue_inserted: usize,
    pub sessions_inserted: usize,
    pub messages_inserted: usize,
    pub transcripts_inserted: usize,
    pub ratings_inserted: usize,
    pub channels_inserted: usize,
    pub events_inserted: usize,
}

impl SeedOutcome {
    pub fn total_inserted(&self) -> usize {
        self.agents_inserted
            + self.queue_inserted
            + self.sessions_inserted
            + self.messages_inserted
            + self.transcripts_inserted
            + self.ratings_inserted
            + self.channels_inserted
            + self.events_inserted
    }
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

/// Never attach synthetic chats to a real account or an unrelated bot.
pub fn resolve_context(
    conn: &mut diesel::PgConnection,
) -> Result<Option<BranchContext>, diesel::result::Error> {
    let bot = diesel::sql_query(
        "SELECT id FROM bots WHERE branch_id = $1 AND id = $2 \
         AND EXISTS (SELECT 1 FROM users WHERE id = $3)",
    )
    .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
    .bind::<SqlUuid, _>(SAMPLE_BOT_ID)
    .bind::<SqlUuid, _>(SAMPLE_USER_ID)
    .get_result::<IdRow>(conn)
    .optional()?;
    Ok(bot.map(|row| BranchContext {
        bot_id: row.id,
        user_id: SAMPLE_USER_ID,
    }))
}

fn sample_branch_exists(
    conn: &mut diesel::PgConnection,
) -> Result<bool, diesel::result::Error> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let row = diesel::sql_query("SELECT COUNT(*)::BIGINT AS count FROM branches WHERE id = $1")
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .get_result::<CountRow>(conn)?;
    Ok(row.count > 0)
}

/// Seeds the deterministic fixture into the dedicated sample branch when that
/// branch exists. Safe to call on every schema sync: real tenants are untouched
/// and reruns insert nothing.
pub fn ensure_sample_fixture(
    conn: &mut diesel::PgConnection,
) -> Result<(), diesel::result::Error> {
    if !sample_branch_exists(conn)? {
        return Ok(());
    }
    let context = resolve_context(conn)?;
    let Some(context) = context else {
        return Ok(());
    };
    let outcome = seed_fixture_for_branch(conn, SAMPLE_BRANCH_ID, context.bot_id, context.user_id)?;
    if outcome.total_inserted() > 0 {
        log::info!(
            "bothandoff: sample handoff fixture seeded ({} rows)",
            outcome.total_inserted()
        );
    }
    Ok(())
}

/// Inserts the full deterministic fixture for `branch` using the given bot and
/// user. Every statement is guarded with `ON CONFLICT DO NOTHING` and keyed by
/// `(branch, module, key)`, so repeated calls are idempotent.
pub fn seed_fixture_for_branch(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    user_id: Uuid,
) -> Result<SeedOutcome, diesel::result::Error> {
    if (branch, bot_id, user_id) != (SAMPLE_BRANCH_ID, SAMPLE_BOT_ID, SAMPLE_USER_ID) {
        return Err(diesel::result::Error::NotFound);
    }
    conn.transaction(|tx| seed::seed_all(tx, branch, bot_id, user_id))
}

#[cfg(test)]
mod tests;
