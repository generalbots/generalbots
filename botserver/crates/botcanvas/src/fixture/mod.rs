//! Deterministic, idempotent sample fixture for the Canvas app MVP (#4733).
//!
//! The fixture is app-local: callers pass the sample tenant's
//! org/branch/bot/actor scope and every row id is derived from that scope.
//! It creates one board with a rectangle, ellipse, text label, arrow and
//! curved connector, plus an initial version snapshot, one review comment and
//! an editor grant when the sample editor exists. Re-running never duplicates rows because every
//! insert uses a fixed UUID and `ON CONFLICT DO NOTHING`.

mod plan;
mod seed;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

pub use plan::{
    FixtureBoard, FixtureCollaborator, FixtureComment, FixtureElement, FixturePlan,
    FixtureVersion,
};
pub use seed::{seed_canvas_fixture, seed_canvas_fixture_at, seed_sample_fixture, FixtureRow, FixtureSummary};

use uuid::Uuid;

/// Stable marker shared with `botsampledata`'s branch packs.
pub const SAMPLE_MARKER: &str = "gb-sample";
/// Module name registered in the branch sample-data ledger.
pub const FIXTURE_MODULE: &str = "canvas";

/// Tenant/branch scope used to derive deterministic fixture rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixtureScope {
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub actor_id: Uuid,
}

impl FixtureScope {
    pub fn new(org_id: Uuid, branch_id: Uuid, bot_id: Uuid, actor_id: Uuid) -> Self {
        Self {
            org_id,
            branch_id,
            bot_id,
            actor_id,
        }
    }
}

/// Deterministic fixture row id; changing tenant, branch or bot changes every
/// row id, so two workspaces can never collide.
pub fn canvas_fixture_id(scope: &FixtureScope, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!(
            "{SAMPLE_MARKER}:{}:{}:{}:{FIXTURE_MODULE}:{key}",
            scope.org_id, scope.branch_id, scope.bot_id
        )
        .as_bytes(),
    )
}

// Dedicated sample identities from botsampledata::sample. A free workspace
// may have only the owner. Never create an account or grant an arbitrary seat.
const SAMPLE_EDITOR: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011);

pub fn sample_canvas_scope() -> FixtureScope {
    FixtureScope::new(
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002),
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003),
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004),
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010),
    )
}
