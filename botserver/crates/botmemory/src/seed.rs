//! Deterministic, idempotent sample fixture for the Memory app.
//!
//! Everything is scoped to the dedicated sample tenant/branch/user ids used by
//! `botsampledata::sample` (`0x7000_...`). Rows use deterministic UUIDs and are
//! inserted with `ON CONFLICT (id) DO NOTHING`, so rerunning the seed never
//! duplicates rows and never touches a real tenant. No secrets, PII, outbound
//! effects or paid model calls are involved.
//!
//! Fixture contents:
//! * `user_memories`: fact, preference, goal (pinned) and one branch-shared
//!   event owned by a colleague in the same sample branch;
//! * `chat_preferences`: one readable note for Settings → Memory;
//! * `fixtures/sample-memories.json`: import/export JSON shape (one pinned,
//!   one branch item, and one duplicate of the seeded fact for dry-run skips).

use diesel::sql_query;
use diesel::sql_types::{BigInt, Bool, Float4, Text, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::models::ImportBody;

pub const SAMPLE_ORG_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);
pub const SAMPLE_BOT_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0004);
pub const SAMPLE_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0010);
pub const SAMPLE_PEER_USER_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011);

const SAMPLE_SOURCE: &str = "sample-data";
const SAMPLE_CREATED_AT: &str = "2026-01-01T09:00:00Z";
const SAMPLE_CHAT_KEY: &str = "sample-note";
const SAMPLE_CHAT_VALUE: &str = "Sample note: prefers concise answers with clear next steps.";
const SAMPLE_CHAT_UPDATED_AT: &str = "2026-01-01T08:00:00Z";

/// Inline import/export fixture kept beside the crate.
pub const SAMPLE_IMPORT_JSON: &str = include_str!("../fixtures/sample-memories.json");

/// One deterministic sample memory row.
#[derive(Debug, Clone, PartialEq)]
pub struct SampleMemory {
    pub id: Uuid,
    pub owner_user_id: Uuid,
    pub scope: &'static str,
    pub kind: &'static str,
    pub content: &'static str,
    pub confidence: f32,
    pub pinned: bool,
    pub updated_at: &'static str,
}

/// Result counters for one idempotent seed run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SeedReport {
    pub memories_inserted: usize,
    pub preferences_inserted: usize,
}

/// Stable row id for a sample memory key.
pub fn sample_memory_id(key: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-sample:memory:{SAMPLE_BRANCH_ID}:{key}").as_bytes(),
    )
}

/// The deterministic `user_memories` fixture set (four rows).
pub fn sample_memories() -> Vec<SampleMemory> {
    vec![
        SampleMemory {
            id: sample_memory_id("fact"),
            owner_user_id: SAMPLE_USER_ID,
            scope: "private",
            kind: "fact",
            content: "Sample fact: the demo workspace plans releases in two-week cycles.",
            confidence: 0.9,
            pinned: false,
            updated_at: "2026-01-01T09:00:00Z",
        },
        SampleMemory {
            id: sample_memory_id("preference"),
            owner_user_id: SAMPLE_USER_ID,
            scope: "private",
            kind: "preference",
            content: "Sample preference: prefers concise status updates with clear next steps.",
            confidence: 0.85,
            pinned: false,
            updated_at: "2026-01-01T10:00:00Z",
        },
        SampleMemory {
            id: sample_memory_id("goal"),
            owner_user_id: SAMPLE_USER_ID,
            scope: "private",
            kind: "goal",
            content: "Sample goal: finish the workspace onboarding checklist this quarter.",
            confidence: 0.92,
            pinned: true,
            updated_at: "2026-01-01T11:00:00Z",
        },
        SampleMemory {
            id: sample_memory_id("branch-event"),
            owner_user_id: SAMPLE_PEER_USER_ID,
            scope: "branch",
            kind: "event",
            content: "Sample event: the team workshop is scheduled for the third Thursday of the month.",
            confidence: 0.8,
            pinned: false,
            updated_at: "2026-01-01T12:00:00Z",
        },
    ]
}

/// Parses the JSON fixture used by import dry-run/export checks.
pub fn sample_import_body() -> Result<ImportBody, String> {
    serde_json::from_str(SAMPLE_IMPORT_JSON)
        .map_err(|error| format!("sample memory import fixture is invalid: {error}"))
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

#[derive(diesel::QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    present: bool,
}

/// Seeds the sample tenant's memory fixture. Idempotent: deterministic row ids
/// plus `ON CONFLICT DO NOTHING` for memories and a count probe for the chat
/// preference note.
pub fn seed_sample(conn: &mut diesel::PgConnection) -> Result<SeedReport, String> {
    let sample_branch: ExistsRow =
        sql_query("SELECT EXISTS(SELECT 1 FROM branches WHERE id = $1) AS present")
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .get_result(conn)
            .map_err(|error| format!("sample branch probe failed: {error}"))?;
    if !sample_branch.present {
        return Err("sample branch is not available; sample tenant must be seeded first".to_string());
    }

    let mut report = SeedReport::default();
    for row in sample_memories() {
        let inserted = sql_query(
            "INSERT INTO user_memories \
             (id, org_id, branch_id, owner_user_id, scope, kind, content, source, confidence, \
              pinned, superseded_by, embedding_ref, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, NULL, NULL, \
                     $11::timestamptz, $12::timestamptz) \
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(row.id)
        .bind::<SqlUuid, _>(SAMPLE_ORG_ID)
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .bind::<SqlUuid, _>(row.owner_user_id)
        .bind::<Text, _>(row.scope)
        .bind::<Text, _>(row.kind)
        .bind::<Text, _>(row.content)
        .bind::<Text, _>(SAMPLE_SOURCE)
        .bind::<Float4, _>(row.confidence)
        .bind::<Bool, _>(row.pinned)
        .bind::<Text, _>(SAMPLE_CREATED_AT)
        .bind::<Text, _>(row.updated_at)
        .execute(conn)
        .map_err(|error| format!("sample memory seed failed: {error}"))?;
        report.memories_inserted += inserted;
    }

    let existing: CountRow = sql_query(
        "SELECT count(*) AS n FROM chat_preferences \
         WHERE user_id = $1 AND memory_key = $2 AND bot_id IS NULL",
    )
    .bind::<SqlUuid, _>(SAMPLE_USER_ID)
    .bind::<Text, _>(SAMPLE_CHAT_KEY)
    .get_result(conn)
    .map_err(|error| format!("sample chat preference probe failed: {error}"))?;
    if existing.n == 0 {
        let inserted = sql_query(
            "INSERT INTO chat_preferences \
             (user_id, bot_id, memory_key, memory_value, created_at, updated_at) \
             VALUES ($1, NULL, $2, $3, $4::timestamptz, $5::timestamptz)",
        )
        .bind::<SqlUuid, _>(SAMPLE_USER_ID)
        .bind::<Text, _>(SAMPLE_CHAT_KEY)
        .bind::<Text, _>(SAMPLE_CHAT_VALUE)
        .bind::<Text, _>(SAMPLE_CHAT_UPDATED_AT)
        .bind::<Text, _>(SAMPLE_CHAT_UPDATED_AT)
        .execute(conn)
        .map_err(|error| format!("sample chat preference seed failed: {error}"))?;
        report.preferences_inserted = inserted;
    }

    Ok(report)
}

#[cfg(test)]
#[path = "seed_tests.rs"]
mod seed_tests;
