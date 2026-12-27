//! Deterministic, idempotent Attendant sample fixture (#4727).
//!
//! The dedicated sample branch receives the full demo surface: a Support queue,
//! two online agents, waiting/active/ended sessions with messages and an
//! attachment, a transfer, tags, canned responses, wrap-up codes and a stored
//! wrap-up record. Real branches only receive the fixture when an administrator
//! calls `POST /api/attendant/fixture`; every row is fixed by branch + key and
//! inserted with `ON CONFLICT DO NOTHING`.

mod data;
mod seed;

use diesel::sql_types::{BigInt, Uuid as SqlUuid};
use diesel::{OptionalExtension, QueryableByName, RunQueryDsl};
use serde::Serialize;
use uuid::Uuid;

/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
/// Sample bot bound to the sample branch.
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
/// Sample organization bound to the sample branch.
pub const SAMPLE_ORG_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);

/// Deterministic fixture UUID in the same namespace as the sample packs.
pub fn sample_row_id(branch: Uuid, module: &str, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:{module}:{key}").as_bytes(),
    )
}

/// Counts returned by `seed_fixture_for_branch`; a rerun reports zero inserted.
#[derive(Debug, Default, Serialize)]
pub struct SeedOutcome {
    pub branch_id: String,
    pub queues_inserted: usize,
    pub agents_inserted: usize,
    pub queue_agents_inserted: usize,
    pub sessions_inserted: usize,
    pub messages_inserted: usize,
    pub attachments_inserted: usize,
    pub transfers_inserted: usize,
    pub tags_inserted: usize,
    pub canned_inserted: usize,
    pub wrap_up_codes_inserted: usize,
    pub wrap_ups_inserted: usize,
}

impl SeedOutcome {
    pub fn total_inserted(&self) -> usize {
        self.queues_inserted
            + self.agents_inserted
            + self.queue_agents_inserted
            + self.sessions_inserted
            + self.messages_inserted
            + self.attachments_inserted
            + self.transfers_inserted
            + self.tags_inserted
            + self.canned_inserted
            + self.wrap_up_codes_inserted
            + self.wrap_ups_inserted
    }
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

fn scalar_count(conn: &mut diesel::PgConnection, sql: &str, id: Uuid) -> Result<i64, diesel::result::Error> {
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(id)
        .get_result::<CountRow>(conn)
        .map(|row| row.count)
}

/// Resolves the real bot and organization owning `branch`.
pub fn resolve_branch_context(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
) -> Result<Option<(Uuid, Uuid)>, diesel::result::Error> {
    use diesel::prelude::*;
    botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch))
        .select((botschema::bots::org_id, botschema::bots::id))
        .order(botschema::bots::created_at.asc())
        .first::<(Uuid, Uuid)>(conn)
        .optional()
}

/// Seeds the deterministic fixture into the dedicated sample branch when that
/// branch exists. Safe to call on reads: a pre-seeded sample tenant returns
/// immediately and real tenants are untouched.
pub fn ensure_sample_fixture(
    conn: &mut diesel::PgConnection,
) -> Result<(), diesel::result::Error> {
    let branch_exists = scalar_count(
        conn,
        "SELECT COUNT(*)::BIGINT AS count FROM branches WHERE id = $1",
        SAMPLE_BRANCH_ID,
    )?;
    if branch_exists == 0 {
        return Ok(());
    }
    let marker = sample_row_id(SAMPLE_BRANCH_ID, "attendant", "active-billing");
    let already_seeded = scalar_count(
        conn,
        "SELECT COUNT(*)::BIGINT AS count FROM attendant_sessions WHERE id = $1",
        marker,
    )?;
    if already_seeded > 0 {
        return Ok(());
    }
    let Some((org_id, bot_id)) = resolve_branch_context(conn, SAMPLE_BRANCH_ID)? else {
        return Ok(());
    };
    let org_id = if org_id.is_nil() { SAMPLE_ORG_ID } else { org_id };
    let outcome = seed_fixture_for_branch(conn, SAMPLE_BRANCH_ID, bot_id, org_id)?;
    if outcome.total_inserted() > 0 {
        log::info!(
            "botattendant: sample fixture seeded ({} rows)",
            outcome.total_inserted()
        );
    }
    Ok(())
}

/// Inserts the full deterministic fixture for `branch` using the given bot and
/// organization. Every statement uses fixed UUIDs and `ON CONFLICT DO NOTHING`,
/// so repeated calls are idempotent.
pub fn seed_fixture_for_branch(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    bot_id: Uuid,
    org_id: Uuid,
) -> Result<SeedOutcome, diesel::result::Error> {
    seed::seed_all(conn, branch, bot_id, org_id)
}

#[cfg(test)]
mod tests;
