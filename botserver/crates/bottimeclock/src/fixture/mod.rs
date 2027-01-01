//! Deterministic, idempotent sample fixture for the Time Clock app (#4782).
//!
//! The fixture is intentionally app-local: callers pass the sample tenant's
//! branch/bot/actor scope and every row is derived from that scope. It creates
//! two HR employees (no real PII), today's punches covering clocked-in,
//! on-break and clocked-out runs, last week's complete records, one pending
//! and one approved overtime request, a monthly report, weekday schedules,
//! one overtime rule and the sample actor's verified employee link. Re-running
//! never duplicates rows because every id is a UUID v5 of the branch and a
//! stable logical key.

mod plan;
mod seed;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use plan::{
    FixtureEmployee, FixtureIdentityLink, FixtureOvertime, FixturePlan, FixturePunch,
    FixtureRecord, FixtureReport, FixtureRule, FixtureSchedule,
};
pub use seed::{
    ensure_fixture_schema_on, seed_timeclock_fixture, seed_timeclock_fixture_at, FixtureRow,
    FixtureSummary,
};

use uuid::Uuid;

/// Stable marker shared with `botsampledata`'s branch packs.
pub const SAMPLE_MARKER: &str = "gb-sample";
/// Module name registered in the branch sample-data ledger.
pub const FIXTURE_MODULE: &str = "timeclock";

/// Tenant/branch scope used to derive deterministic fixture rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureScope {
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub actor_id: Uuid,
}

impl FixtureScope {
    pub fn new(branch_id: Uuid, bot_id: Uuid, actor_id: Uuid) -> Self {
        Self {
            branch_id,
            bot_id,
            actor_id,
        }
    }
}

/// Deterministic fixture row id; matches `botsampledata::branch::row_id`.
pub fn timeclock_row_id(branch_id: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("{SAMPLE_MARKER}:{branch_id}:{FIXTURE_MODULE}:{key}").as_bytes(),
    )
}
