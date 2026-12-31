use axum::http::StatusCode;
use botcore::shared::utils::DbPool;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use diesel::{sql_query, OptionalExtension};
use uuid::Uuid;

use crate::db;

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    ensure_schema_for_pool(pool)
}

pub fn ensure_schema_for_pool(pool: &DbPool) -> Result<(), (StatusCode, String)> {
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    sql_query(
        "CREATE TABLE IF NOT EXISTS editor_files (
            id UUID PRIMARY KEY,
            org_id UUID,
            branch_id UUID,
            path TEXT NOT NULL,
            content TEXT NOT NULL DEFAULT '',
            drive_bucket TEXT NOT NULL DEFAULT '',
            drive_path TEXT NOT NULL DEFAULT '',
            revision TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
        )",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    for statement in [
        "ALTER TABLE editor_files ADD COLUMN IF NOT EXISTS org_id UUID",
        "ALTER TABLE editor_files ADD COLUMN IF NOT EXISTS branch_id UUID",
        "ALTER TABLE editor_files ADD COLUMN IF NOT EXISTS drive_bucket TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE editor_files ADD COLUMN IF NOT EXISTS drive_path TEXT NOT NULL DEFAULT ''",
        "ALTER TABLE editor_files ADD COLUMN IF NOT EXISTS revision TEXT NOT NULL DEFAULT ''",
    ] {
        sql_query(statement)
            .execute(&mut conn)
            .map_err(db::map_diesel_err)?;
    }
    sql_query(
        "CREATE INDEX IF NOT EXISTS editor_files_branch_path_idx \
         ON editor_files (org_id, branch_id, path)",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(())
}

/// Deterministic row id for a branch file, shared by the seed and save paths.
pub fn file_id(branch_id: Uuid, path: &str) -> Uuid {
    Uuid::new_v5(
        &Uuid::NAMESPACE_OID,
        format!("gb-editor:{branch_id}:{path}").as_bytes(),
    )
}

/// Insert or replace one branch file record. The filesystem remains the
/// canonical workspace; this row keeps the path <-> Drive mapping and the
/// latest persisted revision for reload/audit.
pub fn upsert_file_record(
    pool: &DbPool,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
    path: &str,
    content: &str,
    drive_bucket: &str,
    drive_path: &str,
    revision: &str,
) -> Result<(), String> {
    let Some(branch) = branch_id else {
        return Ok(());
    };
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let org = org_id.unwrap_or_else(Uuid::nil);
    sql_query(
        "INSERT INTO editor_files \
         (id, org_id, branch_id, path, content, drive_bucket, drive_path, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW()) \
         ON CONFLICT (id) DO UPDATE SET \
             org_id = EXCLUDED.org_id, branch_id = EXCLUDED.branch_id, \
             path = EXCLUDED.path, content = EXCLUDED.content, \
             drive_bucket = EXCLUDED.drive_bucket, drive_path = EXCLUDED.drive_path, \
             revision = EXCLUDED.revision, updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(file_id(branch, path))
    .bind::<SqlUuid, _>(org)
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(path)
    .bind::<Text, _>(content)
    .bind::<Text, _>(drive_bucket)
    .bind::<Text, _>(drive_path)
    .bind::<Text, _>(revision)
    .execute(&mut conn)
    .map_err(|e| format!("upsert editor file {path}: {e}"))?;
    Ok(())
}

/// Insert a deterministic fixture row without overwriting a file the user has
/// already saved. Idempotent on rerun.
pub fn insert_fixture_file(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    path: &str,
    content: &str,
    drive_bucket: &str,
    drive_path: &str,
    revision: &str,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    sql_query(
        "INSERT INTO editor_files \
         (id, org_id, branch_id, path, content, drive_bucket, drive_path, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NOW()) \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(file_id(branch_id, path))
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(path)
    .bind::<Text, _>(content)
    .bind::<Text, _>(drive_bucket)
    .bind::<Text, _>(drive_path)
    .bind::<Text, _>(revision)
    .execute(&mut conn)
    .map_err(|e| format!("seed editor file {path}: {e}"))?;
    Ok(())
}

#[derive(diesel::QueryableByName)]
struct MappingRow {
    #[diesel(sql_type = Nullable<Text>)]
    drive_bucket: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    drive_path: Option<String>,
}

/// Resolve the stored Drive mapping for one branch path, if any.
pub fn lookup_mapping(
    pool: &DbPool,
    branch_id: Uuid,
    path: &str,
) -> Option<(String, String)> {
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(e) => {
            log::warn!("boteditor mapping lookup skipped: {e}");
            return None;
        }
    };
    let result: Result<Option<MappingRow>, _> = sql_query(
        "SELECT drive_bucket, drive_path FROM editor_files \
         WHERE branch_id = $1 AND path = $2 ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(path)
    .get_result(&mut conn)
    .optional();
    match result {
        Ok(Some(row)) => {
            let bucket = row.drive_bucket.unwrap_or_default();
            let drive_path = row.drive_path.unwrap_or_default();
            if bucket.is_empty() && drive_path.is_empty() {
                None
            } else {
                Some((bucket, drive_path))
            }
        }
        Ok(None) => None,
        Err(e) => {
            log::warn!("boteditor mapping lookup failed for {path}: {e}");
            None
        }
    }
}

/// Derive the mapping from the verified workspace, even when the desktop
/// was launched with a different default bot.
pub(crate) fn branch_mapping(pool: &DbPool, branch: Uuid, path: &str) -> Option<(String, String)> {
    #[derive(QueryableByName)]
    struct Location {
        #[diesel(sql_type = Text)]
        name: String,
        #[diesel(sql_type = Text)]
        branch_slug: String,
        #[diesel(sql_type = Text)]
        org_slug: String,
    }
    let mut conn = pool.get().ok()?;
    let row = sql_query(
        "SELECT b.name, br.slug AS branch_slug, o.slug AS org_slug FROM bots b \
         JOIN branches br ON br.id = b.branch_id AND br.org_id = b.org_id \
         JOIN organizations o ON o.org_id = br.org_id \
         WHERE br.id = $1 AND b.is_active AND br.is_active \
         ORDER BY b.is_default_for_branch DESC NULLS LAST, b.id LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .get_result::<Location>(&mut conn)
    .ok()?;
    let location = botbasic_core::utils::resolve_bot_drive_location(
        &row.name, Some(&row.branch_slug), Some(&row.org_slug),
    );
    let key = location.key_for(&format!("editor/{path}"));
    Some((location.bucket, key))
}

/// Deterministic fallback mapping used when a file was created outside the
/// seed: the workspace path maps to `editor/{path}` in the branch bucket.
pub fn mapping_or_default(
    pool: &DbPool,
    branch_id: Option<Uuid>,
    state_bucket: &str,
    path: &str,
) -> (String, String) {
    if let Some(branch) = branch_id {
        if let Some((bucket, key)) = lookup_mapping(pool, branch, path) {
            // Preserve explicit mappings. Re-resolve legacy implicit editor keys.
            if key != format!("editor/{path}") || (bucket != state_bucket && bucket != "sample.gbai") {
                return (bucket, key);
            }
        }
        return branch_mapping(pool, branch, path).unwrap_or_default();
    }
    (state_bucket.to_string(), format!("editor/{path}"))
}
