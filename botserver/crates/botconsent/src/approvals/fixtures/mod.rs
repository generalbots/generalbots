//! Deterministic, idempotent, tenant/branch-scoped sample fixture (#4723).
//!
//! The dedicated sample tenant/branch is seeded automatically when the
//! approvals queue is read, so a fresh demo login shows every lifecycle stage
//! without manual setup: draft, in review, awaiting signature, signed,
//! published and invalidated. An administrator can also seed the same
//! fixture into the signed-in workspace with `POST /api/approvals/fixture`.
//!
//! Every record id, decision id, artifact id and timestamp is fixed by the
//! branch + fixture key; seeding skips records that already exist, so a rerun
//! inserts nothing and never overwrites a reviewer's real decisions. The
//! store itself remains tenant-scoped; fixture ids carry the branch so two
//! branches in one tenant have distinct fixtures.

mod data;
mod records;

use serde::Serialize;
use uuid::Uuid;

use super::store::ApprovalStore;

pub use records::FixtureActors;

/// Stable fixture version returned by the seed endpoint.
pub const FIXTURE_VERSION: &str = "approvals-mvp-v1";
/// Dedicated sample tenant (mirrors `botsampledata::sample::SAMPLE_TENANT_ID`).
pub const SAMPLE_TENANT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0001);
/// Dedicated sample branch (mirrors `botsampledata::sample::SAMPLE_BRANCH_ID`).
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);
const SAMPLE_OWNER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011);
const SAMPLE_REVIEWER_B_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0012);
const SAMPLE_APPROVER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0013);

/// Fixture record keys in display order (each key becomes a record id).
pub const FIXTURE_KEYS: [&str; 6] = [
    "draft",
    "in-review",
    "awaiting-signature",
    "signed",
    "published",
    "invalidated",
];

/// Deterministic fixture UUID in the shared sample namespace; includes the
/// branch so two branches never collide.
pub fn fixture_id(branch: Uuid, key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:{branch}:approvals:{key}").as_bytes(),
    )
}

/// Actor ids used by the fixture route. The sample branch maps them to the
/// deterministic sample users so the demo accounts can decide/sign; other
/// branches derive stable actor ids from the branch.
impl FixtureActors {
    #[must_use]
    pub fn sample(branch: Uuid) -> Self {
        if branch == SAMPLE_BRANCH_ID {
            return Self {
                owner: SAMPLE_OWNER_ID.to_string(),
                draft_owner: SAMPLE_USER_ID.to_string(),
                reviewer_a: SAMPLE_USER_ID.to_string(),
                reviewer_b: SAMPLE_REVIEWER_B_ID.to_string(),
                approver: SAMPLE_APPROVER_ID.to_string(),
                signer: SAMPLE_USER_ID.to_string(),
            };
        }
        let actor = |key: &str| fixture_actor(branch, key).to_string();
        Self {
            owner: actor("owner"),
            draft_owner: actor("draft-owner"),
            reviewer_a: actor("reviewer-a"),
            reviewer_b: actor("reviewer-b"),
            approver: actor("approver"),
            signer: actor("signer"),
        }
    }
}

pub(super) fn fixture_actor(branch: Uuid, key: &str) -> Uuid {
    fixture_id(branch, &format!("actor:{key}"))
}

/// Counts and ids returned by `ApprovalStore::seed_fixture`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FixtureReport {
    pub fixture: String,
    pub tenant: String,
    pub branch_id: Uuid,
    pub inserted: usize,
    pub skipped: usize,
    pub record_ids: Vec<Uuid>,
}

impl ApprovalStore {
    /// Seeds the deterministic fixture for one tenant/branch. Existing fixture
    /// records are left untouched (including any decisions already made), so
    /// repeated calls report `inserted == 0`.
    pub fn seed_fixture(&self, tenant: &str, branch: &str) -> Result<FixtureReport, String> {
        let branch_id = Uuid::parse_str(branch.trim()).unwrap_or_else(|_| {
            Uuid::new_v5(
                &Uuid::NAMESPACE_OID,
                format!("gb-sample:{tenant}:branch:{branch}").as_bytes(),
            )
        });
        let rows = data::build_records(tenant, branch_id, &self.secret);
        let mut records = self.write()?;
        let mut inserted = 0usize;
        let mut skipped = 0usize;
        let mut record_ids = Vec::with_capacity(rows.len());
        for (record, content) in rows {
            let id = record.id;
            record_ids.push(id);
            if records.contains_key(&(tenant.to_string(), id)) {
                skipped += 1;
                continue;
            }
            let captured_at = record.created_at;
            self.revisions
                .capture(tenant, &record, &content, captured_at)?;
            records.insert((tenant.to_string(), id), record);
            inserted += 1;
        }
        Ok(FixtureReport {
            fixture: FIXTURE_VERSION.to_string(),
            tenant: tenant.to_string(),
            branch_id,
            inserted,
            skipped,
            record_ids,
        })
    }
}
