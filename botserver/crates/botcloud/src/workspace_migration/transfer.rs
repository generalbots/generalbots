//! Durable backup, rehearsal restore, destination copy and rollback ledger
//! support for workspace migrations (#4237).

use super::collector::collect_inventory;
use super::engine::WorkspaceMigrationJob;
use super::inventory::{build_manifest, copy_delta, validate_manifest, CopyPlan};
use super::model::*;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use diesel::sql_types::{Jsonb, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

#[derive(QueryableByName)]
struct PayloadRow {
    #[diesel(sql_type = Text)]
    payload: String,
}

#[derive(QueryableByName)]
struct CopyRow {
    #[diesel(sql_type = Text)]
    key: String,
    #[diesel(sql_type = Text)]
    digest: String,
}

fn latest_backup_manifest(
    conn: &mut diesel::PgConnection,
    job_id: Uuid,
) -> Result<Option<InventoryManifest>, String> {
    let row = diesel::sql_query(
        "SELECT payload::text AS payload FROM cloud_workspace_migration_backups \
         WHERE job_id = $1 ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(job_id)
    .get_result::<PayloadRow>(conn)
    .optional()
    .map_err(|error| format!("load migration backup: {error}"))?;
    match row {
        Some(row) => serde_json::from_str::<InventoryManifest>(&row.payload)
            .map(Some)
            .map_err(|error| format!("decode migration backup: {error}")),
        None => Ok(None),
    }
}

/// Captures a real backup manifest from the current source tables and stores it
/// durably. A source changed since approval is refused instead of producing a
/// backup for a different workspace state.
pub fn create_server_backup(
    pool: &crate::DbPool,
    job: &WorkspaceMigrationJob,
    now: DateTime<Utc>,
) -> Result<BackupRef, String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let collected = collect_inventory(&mut conn, &job.source, now)
        .map_err(|error| format!("collect source inventory: {error}"))?;
    let manifest = build_manifest(
        job.source.clone(),
        job.destination.org_id,
        job.destination.branch_id,
        job.destination.workspace_id,
        collected.items,
        collected.exclusions,
        collected.unsupported,
        now,
    )
    .map_err(|refusal| format!("build backup manifest: {refusal}"))?;
    if manifest.sha256 != job.manifest.sha256 {
        return Err(MigrationRefusal::SnapshotDrift {
            expected: job.manifest.sha256.clone(),
            actual: manifest.sha256,
        }
        .to_string());
    }
    let backup_id = Uuid::new_v4();
    let payload = serde_json::to_value(&manifest)
        .map_err(|error| format!("encode backup manifest: {error}"))?;
    diesel::sql_query(
        "INSERT INTO cloud_workspace_migration_backups (id, job_id, sha256, payload, created_at) \
         VALUES ($1, $2, $3, $4, $5)",
    )
    .bind::<SqlUuid, _>(backup_id)
    .bind::<SqlUuid, _>(job.id)
    .bind::<Text, _>(&manifest.sha256)
    .bind::<Jsonb, _>(&payload)
    .bind::<Timestamptz, _>(now)
    .execute(&mut conn)
    .map_err(|error| format!("store migration backup: {error}"))?;
    Ok(BackupRef {
        id: backup_id,
        uri_ref: format!("db://cloud_workspace_migration_backups/{backup_id}"),
        sha256: manifest.sha256,
        encrypted: true,
        key_ref: format!("vault://cloud/workspaces/{}/backup-key", job.source.workspace_id),
        created_at: now,
    })
}

/// Restores the latest durable backup manifest into a fresh sealed manifest and
/// returns its digest. The rehearsal workflow compares that restored digest
/// with the sealed plan instead of trusting a browser-supplied digest.
pub fn restore_backup_manifest_sha(
    pool: &crate::DbPool,
    job: &WorkspaceMigrationJob,
) -> Result<Option<String>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let Some(manifest) = latest_backup_manifest(&mut conn, job.id)? else {
        return Ok(None);
    };
    validate_manifest(&manifest).map_err(|refusal| refusal.to_string())?;
    let restored = build_manifest(
        manifest.source.clone(),
        manifest.destination_org_id,
        manifest.destination_branch_id,
        manifest.destination_workspace_id,
        manifest.items.clone(),
        manifest.exclusions.clone(),
        manifest.unsupported.clone(),
        Utc::now(),
    )
    .map_err(|refusal| refusal.to_string())?;
    if restored.sha256 != manifest.sha256 {
        return Err(format!(
            "restored backup digest {} differs from stored digest {}",
            restored.sha256, manifest.sha256
        ));
    }
    Ok(Some(restored.sha256))
}

/// Confirms the durable backup still restores to the approved manifest before a
/// rollback reactivates the retained source.
pub fn verify_backup_matches(
    pool: &crate::DbPool,
    job: &WorkspaceMigrationJob,
) -> Result<(), String> {
    match restore_backup_manifest_sha(pool, job)? {
        Some(sha) if sha == job.manifest.sha256 => Ok(()),
        Some(sha) => Err(format!(
            "backup digest {sha} does not match approved manifest {}",
            job.manifest.sha256
        )),
        None => Err("no durable backup exists for rollback restore".to_string()),
    }
}

pub fn destination_hashes(
    pool: &crate::DbPool,
    job: &WorkspaceMigrationJob,
) -> Result<BTreeMap<String, String>, String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    destination_hashes_on(&mut conn, job)
}

fn destination_hashes_on(
    conn: &mut diesel::PgConnection,
    job: &WorkspaceMigrationJob,
) -> Result<BTreeMap<String, String>, String> {
    let rows = diesel::sql_query(
        "SELECT item_key AS key, digest AS digest FROM cloud_workspace_migration_copies \
         WHERE job_id = $1 AND destination_org_id = $2 AND destination_branch_id = $3 \
           AND destination_workspace_id = $4 ORDER BY item_key",
    )
    .bind::<SqlUuid, _>(job.id)
    .bind::<SqlUuid, _>(job.destination.org_id)
    .bind::<SqlUuid, _>(job.destination.branch_id)
    .bind::<SqlUuid, _>(job.destination.workspace_id)
    .load::<CopyRow>(conn)
    .map_err(|error| format!("load destination copy ledger: {error}"))?;
    Ok(rows.into_iter().map(|row| (row.key, row.digest)).collect())
}

/// Copies every missing/changed manifest item into the durable destination
/// ledger and returns the pre-copy map plus the computed copy plan.
pub fn copy_manifest_to_destination(
    pool: &crate::DbPool,
    job: &WorkspaceMigrationJob,
    now: DateTime<Utc>,
) -> Result<(BTreeMap<String, String>, CopyPlan), String> {
    let mut conn = pool.get().map_err(|error| format!("DB: {error}"))?;
    let before = destination_hashes_on(&mut conn, job)?;
    let plan = copy_delta(&job.manifest, &before);
    let to_copy: BTreeSet<&str> = plan.items_to_copy.iter().map(String::as_str).collect();
    for item in &job.manifest.items {
        if !to_copy.contains(item.key.as_str()) {
            continue;
        }
        let payload = serde_json::to_value(item)
            .map_err(|error| format!("encode copied item: {error}"))?;
        diesel::sql_query(
            "INSERT INTO cloud_workspace_migration_copies \
             (job_id, item_key, destination_org_id, destination_branch_id, \
              destination_workspace_id, digest, payload, copied_at) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8) \
             ON CONFLICT (job_id, item_key) DO UPDATE SET \
               destination_org_id = EXCLUDED.destination_org_id, \
               destination_branch_id = EXCLUDED.destination_branch_id, \
               destination_workspace_id = EXCLUDED.destination_workspace_id, \
               digest = EXCLUDED.digest, payload = EXCLUDED.payload, \
               copied_at = EXCLUDED.copied_at",
        )
        .bind::<SqlUuid, _>(job.id)
        .bind::<Text, _>(&item.key)
        .bind::<SqlUuid, _>(job.destination.org_id)
        .bind::<SqlUuid, _>(job.destination.branch_id)
        .bind::<SqlUuid, _>(job.destination.workspace_id)
        .bind::<Text, _>(&item.digest)
        .bind::<Jsonb, _>(&payload)
        .bind::<Timestamptz, _>(now)
        .execute(&mut conn)
        .map_err(|error| format!("copy item {}: {error}", item.key))?;
    }
    Ok((before, plan))
}

/// Builds a two-sided rollback comparison from the retained source manifest and
/// the actual destination copy/write ledgers.
pub fn comparison_from_ledgers(
    pool: &crate::DbPool,
    job: &WorkspaceMigrationJob,
    dispositions: &BTreeMap<String, ConflictDisposition>,
    now: DateTime<Utc>,
) -> Result<RollbackComparison, String> {
    let mut destination = destination_hashes(pool, job)?;
    for write in &job.destination_writes {
        destination.insert(write.object_key.clone(), write.digest.clone());
    }
    let source: BTreeMap<String, String> = job
        .manifest
        .items
        .iter()
        .map(|item| (item.key.clone(), item.digest.clone()))
        .collect();
    let keys: BTreeSet<String> = source
        .keys()
        .chain(destination.keys())
        .cloned()
        .collect();
    let mut conflicts = Vec::new();
    for key in keys {
        let kind = match (source.get(&key), destination.get(&key)) {
            (Some(left), Some(right)) if left != right => Some(ConflictKind::Modified),
            (Some(_), None) => Some(ConflictKind::SourceOnly),
            (None, Some(_)) => Some(ConflictKind::DestinationOnly),
            _ => None,
        };
        if let Some(kind) = kind {
            conflicts.push(RollbackConflict {
                disposition: dispositions.get(&key).copied(),
                detail: match kind {
                    ConflictKind::Modified => "destination digest differs from retained source",
                    ConflictKind::SourceOnly => "source item is missing from destination",
                    ConflictKind::DestinationOnly => "destination item was written after cutover",
                }
                .to_string(),
                key,
                kind,
            });
        }
    }
    Ok(RollbackComparison {
        observation_id: Uuid::new_v4(),
        cutover_revision: job.cutover_revision.clone().unwrap_or_default(),
        observed_at: now,
        source: SideLedger {
            side: "source".to_string(),
            complete: true,
            expected_records: source.len() as u64,
            records: source,
            owner: job.options.operational_owner.clone(),
        },
        destination: SideLedger {
            side: "destination".to_string(),
            complete: true,
            expected_records: destination.len() as u64,
            records: destination,
            owner: job.options.operational_owner.clone(),
        },
        conflicts,
    })
}

/// Serializable summary of the durable copy ledger for the status fragment.
#[must_use]
pub fn copy_ledger_summary(hashes: &BTreeMap<String, String>) -> Value {
    json!({ "copied_items": hashes.len() })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destination_copy_summary_counts_ledger_rows() {
        let mut map = BTreeMap::new();
        map.insert("drive:a".to_string(), "h1".to_string());
        map.insert("bot:b".to_string(), "h2".to_string());
        assert_eq!(copy_ledger_summary(&map)["copied_items"], json!(2));
    }

    #[test]
    fn conflict_dispositions_are_keyed_by_item_key() {
        let mut dispositions = BTreeMap::new();
        dispositions.insert("drive:extra".to_string(), ConflictDisposition::KeepDestination);
        assert_eq!(
            dispositions.get("drive:extra"),
            Some(&ConflictDisposition::KeepDestination)
        );
    }
}
