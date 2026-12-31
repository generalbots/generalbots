//! Persistence for the XRM connector: immutable runs, the map document, the
//! cutover row and its approvals.
//!
//! Every run is written once with its own SHA-256. Nothing here updates an old
//! run: a rescan or a new dry run appends a row, so a report the operator
//! downloaded always keeps the exact bytes it was signed for.

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::map::{MapEntry, MigrationMap};
use super::source::TableSnapshot;

/// One persisted run, as the API returns it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRecord {
    pub id: Uuid,
    pub kind: String,
    pub snapshot_id: Option<String>,
    pub map_version: Option<i32>,
    pub counts: Value,
    pub checksums: Value,
    pub report: Value,
    pub report_sha256: String,
    pub created_at: DateTime<Utc>,
}

/// SHA-256 of a JSON document, hex encoded.
pub fn sha256_json(value: &Value) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    format!("{:x}", hasher.finalize())
}

#[derive(Debug, diesel::QueryableByName)]
struct RunRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    kind: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    snapshot_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Integer>)]
    map_version: Option<i32>,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    counts: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    checksums: Value,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    report: Value,
    #[diesel(sql_type = diesel::sql_types::Text)]
    report_sha256: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

/// Append one run and return it.
pub fn insert_run(
    conn: &mut PgConnection,
    job_id: Uuid,
    org_id: Uuid,
    branch_id: Uuid,
    kind: &str,
    snapshot_id: Option<&str>,
    map_version: Option<i32>,
    counts: &Value,
    checksums: &Value,
    report: &Value,
    created_by: Uuid,
) -> QueryResult<RunRecord> {
    use diesel::sql_types::{Integer, Jsonb, Nullable, Text, Timestamptz, Uuid as DieselUuid};

    let id = Uuid::new_v4();
    let created_at = Utc::now();
    let sha = sha256_json(report);
    diesel::sql_query(
        "INSERT INTO migration_runs \
         (id, job_id, org_id, branch_id, kind, snapshot_id, map_version, counts, \
          checksums, report, report_sha256, created_by, created_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
    )
    .bind::<DieselUuid, _>(id)
    .bind::<DieselUuid, _>(job_id)
    .bind::<DieselUuid, _>(org_id)
    .bind::<DieselUuid, _>(branch_id)
    .bind::<Text, _>(kind)
    .bind::<Nullable<Text>, _>(snapshot_id)
    .bind::<Nullable<Integer>, _>(map_version)
    .bind::<Jsonb, _>(counts)
    .bind::<Jsonb, _>(checksums)
    .bind::<Jsonb, _>(report)
    .bind::<Text, _>(&sha)
    .bind::<DieselUuid, _>(created_by)
    .bind::<Timestamptz, _>(created_at)
    .execute(conn)?;
    Ok(RunRecord {
        id,
        kind: kind.to_string(),
        snapshot_id: snapshot_id.map(str::to_string),
        map_version,
        counts: counts.clone(),
        checksums: checksums.clone(),
        report: report.clone(),
        report_sha256: sha,
        created_at,
    })
}

/// Latest run of one kind for the job.
pub fn latest_run(
    conn: &mut PgConnection,
    job_id: Uuid,
    kind: &str,
) -> QueryResult<Option<RunRecord>> {
    use diesel::sql_types::{Text, Uuid as DieselUuid};
    use diesel::OptionalExtension;

    diesel::sql_query(
        "SELECT id, kind, snapshot_id, map_version, counts, checksums, report, \
         report_sha256, created_at FROM migration_runs \
         WHERE job_id = $1 AND kind = $2 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<Text, _>(kind)
    .get_result::<RunRow>(conn)
    .optional()
    .map(|row| {
        row.map(|row| RunRecord {
            id: row.id,
            kind: row.kind,
            snapshot_id: row.snapshot_id,
            map_version: row.map_version,
            counts: row.counts,
            checksums: row.checksums,
            report: row.report,
            report_sha256: row.report_sha256,
            created_at: row.created_at,
        })
    })
}

/// Replace this job's `xrm_table` surface with the current snapshot.
pub fn save_inventory_items(
    conn: &mut PgConnection,
    job_id: Uuid,
    tables: &[TableSnapshot],
) -> QueryResult<()> {
    use diesel::sql_types::{Jsonb, Text, Uuid as DieselUuid};

    diesel::sql_query("DELETE FROM migration_items WHERE job_id = $1 AND surface = 'xrm_table'")
        .bind::<DieselUuid, _>(job_id)
        .execute(conn)?;
    for table in tables {
        let payload = serde_json::to_value(table).unwrap_or(Value::Null);
        diesel::sql_query(
            "INSERT INTO migration_items (job_id, surface, source_id, payload) \
             VALUES ($1, 'xrm_table', $2, $3) \
             ON CONFLICT (job_id, surface, source_id) DO UPDATE SET payload = EXCLUDED.payload",
        )
        .bind::<DieselUuid, _>(job_id)
        .bind::<Text, _>(&table.table)
        .bind::<Jsonb, _>(payload)
        .execute(conn)?;
    }
    Ok(())
}

/// Persist the map as one row per table plus a meta row with the version.
pub fn save_map(
    conn: &mut PgConnection,
    job_id: Uuid,
    map: &MigrationMap,
) -> QueryResult<MigrationMap> {
    use diesel::sql_types::Uuid as DieselUuid;

    let version = map.version + 1;
    let saved_at = Utc::now().to_rfc3339();
    diesel::sql_query("DELETE FROM migration_identity_map WHERE job_id = $1")
        .bind::<DieselUuid, _>(job_id)
        .execute(conn)?;
    let meta = json!({ "surface": "xrm_map", "version": version, "saved_at": saved_at });
    insert_map_row(conn, job_id, "__meta__", &meta)?;
    for entry in &map.entries {
        let mut payload = serde_json::to_value(entry).unwrap_or(Value::Null);
        if let Value::Object(ref mut object) = payload {
            object.insert("surface".into(), Value::String("xrm_map".into()));
        }
        insert_map_row(conn, job_id, &format!("table:{}", entry.table), &payload)?;
    }
    Ok(MigrationMap {
        version,
        saved_at: Some(saved_at),
        entries: map.entries.clone(),
    })
}

fn insert_map_row(
    conn: &mut PgConnection,
    job_id: Uuid,
    source_id: &str,
    payload: &Value,
) -> QueryResult<()> {
    use diesel::sql_types::{Jsonb, Text, Uuid as DieselUuid};
    diesel::sql_query(
        "INSERT INTO migration_identity_map (job_id, source_id, payload) \
         VALUES ($1, $2, $3) \
         ON CONFLICT (job_id, source_id) DO UPDATE SET payload = EXCLUDED.payload",
    )
    .bind::<DieselUuid, _>(job_id)
    .bind::<Text, _>(source_id)
    .bind::<Jsonb, _>(payload)
    .execute(conn)
    .map(|_| ())
}

#[derive(Debug, diesel::QueryableByName)]
struct MapRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    source_id: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    payload: Value,
}

/// Load this job's map; `None` when it has never been saved.
pub fn load_map(conn: &mut PgConnection, job_id: Uuid) -> QueryResult<Option<MigrationMap>> {
    use diesel::sql_types::Uuid as DieselUuid;

    let rows = diesel::sql_query(
        "SELECT source_id, payload FROM migration_identity_map \
         WHERE job_id = $1 ORDER BY source_id ASC",
    )
    .bind::<DieselUuid, _>(job_id)
    .load::<MapRow>(conn)?;
    if rows.is_empty() {
        return Ok(None);
    }
    let mut version = 0;
    let mut saved_at = None;
    let mut entries: Vec<MapEntry> = Vec::new();
    for row in rows {
        if row.source_id == "__meta__" {
            version = row
                .payload
                .get("version")
                .and_then(Value::as_i64)
                .unwrap_or(0) as i32;
            saved_at = row
                .payload
                .get("saved_at")
                .and_then(Value::as_str)
                .map(str::to_string);
        } else if let Ok(entry) = serde_json::from_value::<MapEntry>(row.payload) {
            entries.push(entry);
        }
    }
    Ok(Some(MigrationMap {
        version,
        saved_at,
        entries,
    }))
}

/// The tenant of a job, refused when the job does not exist.
pub fn job_tenant(conn: &mut PgConnection, job_id: Uuid) -> QueryResult<Option<(Uuid, Uuid)>> {
    Ok(job_scope(conn, job_id)?.map(|(org_id, branch_id, _)| (org_id, branch_id)))
}

/// The tenant of a job plus the bundle worker bot bound to its payload, when
/// the job carries one. The bot lets XRM authorization prove the caller's
/// tenant/branch scope through `TenantScope::resolve`.
pub fn job_scope(
    conn: &mut PgConnection,
    job_id: Uuid,
) -> QueryResult<Option<(Uuid, Uuid, Option<Uuid>)>> {
    use diesel::sql_types::{Nullable, Text, Uuid as DieselUuid};
    use diesel::OptionalExtension;

    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        branch_id: Uuid,
        #[diesel(sql_type = Nullable<Text>)]
        bot_id: Option<String>,
    }
    diesel::sql_query(
        "SELECT org_id, branch_id, payload #>> '{bundle_run,bot_id}' AS bot_id \
         FROM migration_jobs WHERE id = $1",
    )
    .bind::<DieselUuid, _>(job_id)
    .get_result::<Row>(conn)
    .optional()
    .map(|row| {
        row.map(|row| {
            (
                row.org_id,
                row.branch_id,
                row.bot_id
                    .as_deref()
                    .and_then(|value| Uuid::parse_str(value).ok()),
            )
        })
    })
}

pub use super::cutover_store::{
    insert_approval, load_approvals, load_cutover, save_cutover, Approval, CutoverRow,
};
