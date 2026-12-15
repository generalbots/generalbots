//! Cutover row and approvals persistence.
//!
//! Split from `store.rs` to keep both files under the house limit.

use std::collections::BTreeMap;

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use super::store::RunRecord;

/// The cutover document row. Defaults describe an untouched job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutoverRow {
    pub state: String,
    pub freeze_state: String,
    pub cutoff_at: Option<DateTime<Utc>>,
    pub source_writable: bool,
    pub delta: Value,
    pub switch: Value,
    pub verification: Value,
    pub rollback: Value,
    pub decommission: Value,
    pub updated_at: DateTime<Utc>,
}

impl Default for CutoverRow {
    fn default() -> Self {
        Self {
            state: "open".to_string(),
            freeze_state: "unfrozen".to_string(),
            cutoff_at: None,
            source_writable: true,
            delta: json!({}),
            switch: json!({}),
            verification: json!({}),
            rollback: json!({}),
            decommission: json!({}),
            updated_at: Utc::now(),
        }
    }
}

#[derive(Debug, diesel::QueryableByName)]
struct CutoverDbRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    state: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    freeze_state: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    cutoff_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    source_writable: bool,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    delta: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    switch: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    verification: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    rollback: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    decommission: Value,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    updated_at: DateTime<Utc>,
}

pub fn load_cutover(conn: &mut PgConnection, job_id: Uuid) -> QueryResult<CutoverRow> {
    use diesel::sql_types::Uuid as DieselUuid;
    use diesel::OptionalExtension;

    let row = diesel::sql_query(
        "SELECT state, freeze_state, cutoff_at, source_writable, delta, switch, \
         verification, rollback, decommission, updated_at \
         FROM migration_cutover WHERE job_id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .get_result::<CutoverDbRow>(conn)
    .optional()?;
    Ok(row
        .map(|row| CutoverRow {
            state: row.state,
            freeze_state: row.freeze_state,
            cutoff_at: row.cutoff_at,
            source_writable: row.source_writable,
            delta: row.delta,
            switch: row.switch,
            verification: row.verification,
            rollback: row.rollback,
            decommission: row.decommission,
            updated_at: row.updated_at,
        })
        .unwrap_or_default())
}

/// Persist the change only while the cutover row is at the read revision.
pub fn save_cutover(
    conn: &mut PgConnection,
    job_id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    row: &CutoverRow,
    updated_by: Uuid,
) -> QueryResult<bool> {
    use diesel::sql_types::{Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as DieselUuid};

    diesel::sql_query(
        "INSERT INTO migration_cutover \
         (job_id, org_id, branch_id, state, freeze_state, cutoff_at, source_writable, \
          delta, switch, verification, rollback, decommission, updated_by, updated_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14) \
         ON CONFLICT (job_id) DO UPDATE SET state = EXCLUDED.state, \
          freeze_state = EXCLUDED.freeze_state, cutoff_at = EXCLUDED.cutoff_at, \
          source_writable = EXCLUDED.source_writable, delta = EXCLUDED.delta, \
          switch = EXCLUDED.switch, verification = EXCLUDED.verification, \
          rollback = EXCLUDED.rollback, decommission = EXCLUDED.decommission, \
          updated_by = EXCLUDED.updated_by, updated_at = EXCLUDED.updated_at \
          WHERE migration_cutover.org_id = $2 AND migration_cutover.branch_id = $3 \
            AND migration_cutover.updated_at = $15",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<DieselUuid, _>(org_id)
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(&row.state)
    .bind::<Text, _>(&row.freeze_state)
    .bind::<Nullable<Timestamptz>, _>(row.cutoff_at.clone())
    .bind::<Bool, _>(row.source_writable)
    .bind::<Jsonb, _>(&row.delta)
    .bind::<Jsonb, _>(&row.switch)
    .bind::<Jsonb, _>(&row.verification)
    .bind::<Jsonb, _>(&row.rollback)
    .bind::<Jsonb, _>(&row.decommission)
    .bind::<DieselUuid, _>(updated_by)
    .bind::<Timestamptz, _>(Utc::now())
    .bind::<Timestamptz, _>(row.updated_at)
    .execute(conn)
    .map(|count| count == 1)
}

/// One recorded approval (the e-mail is stored, never echoed raw).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Approval {
    pub approver_id: Uuid,
    pub role: String,
    pub decision: String,
    pub note: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, diesel::QueryableByName)]
struct ApprovalRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    approver_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    role: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    decision: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    note: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

pub fn load_approvals(conn: &mut PgConnection, job_id: Uuid) -> QueryResult<Vec<Approval>> {
    use diesel::sql_types::Uuid as DieselUuid;

    diesel::sql_query(
        "SELECT approver_id, role, decision, COALESCE(note, '') AS note, created_at \
         FROM migration_approvals WHERE job_id = $1 ORDER BY created_at ASC",
    )
    .bind::<DieselUuid, _>(job_id)
    .load::<ApprovalRow>(conn)
    .map(|rows| {
        rows.into_iter()
            .map(|row| Approval {
                approver_id: row.approver_id,
                role: row.role,
                decision: row.decision,
                note: row.note.unwrap_or_default(),
                created_at: row.created_at,
            })
            .collect()
    })
}

/// Insert one approval; the primary key makes a duplicate approver impossible.
pub fn insert_approval(
    conn: &mut PgConnection,
    job_id: Uuid,
    approver_id: Uuid,
    approver_email: &str,
    role: &str,
    decision: &str,
    note: &str,
) -> QueryResult<usize> {
    use diesel::sql_types::{Text, Uuid as DieselUuid};

    diesel::sql_query(
        "INSERT INTO migration_approvals \
         (job_id, approver_id, approver_email, role, decision, note) \
         VALUES ($1,$2,$3,$4,$5,$6) \
         ON CONFLICT (job_id, approver_id) DO NOTHING",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<DieselUuid, _>(approver_id)
    .bind::<Text, _>(approver_email)
    .bind::<Text, _>(role)
    .bind::<Text, _>(decision)
    .bind::<Text, _>(note)
    .execute(conn)
}

/// Checksums by table from a run, for the manifest and verification.
pub fn checksum_map(run: &RunRecord) -> BTreeMap<String, String> {
    run.checksums
        .as_object()
        .map(|object| {
            object
                .iter()
                .filter_map(|(key, value)| {
                    value.as_str().map(|value| (key.clone(), value.to_string()))
                })
                .collect()
        })
        .unwrap_or_default()
}
