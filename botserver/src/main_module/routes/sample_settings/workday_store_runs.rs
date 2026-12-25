//! Run and participant storage mutations for sample workday runs (#4244).

use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{BigInt, Integer, Jsonb, Nullable, Text, Uuid as SqlUuid};
use serde_json::json;
use uuid::Uuid;

use super::workday_pack::PackBundle;
use super::workday_store_rows::{
    pool_err, run_short, ParticipantRow, ParticipantSecretRow, Pool, RunRow,
    PARTICIPANT_COLUMNS, RUN_COLUMNS,
};

pub(crate) fn load_run(pool: &Pool, run_id: Uuid) -> Result<Option<RunRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(format!("SELECT {RUN_COLUMNS} FROM sample_workday_runs WHERE id = $1"))
        .bind::<SqlUuid, _>(run_id)
        .get_result::<RunRow>(&mut conn)
        .optional()
        .map_err(|error| pool_err(error))
}

pub(crate) fn load_active_run(pool: &Pool, owner_user_id: Uuid) -> Result<Option<RunRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(format!(
        "SELECT {RUN_COLUMNS} FROM sample_workday_runs \
         WHERE owner_user_id = $1 AND status = 'active' ORDER BY updated_at DESC LIMIT 1"
    ))
    .bind::<SqlUuid, _>(owner_user_id)
    .get_result::<RunRow>(&mut conn)
    .optional()
    .map_err(|error| pool_err(error))
}

pub(crate) fn load_latest_run(pool: &Pool, owner_user_id: Uuid) -> Result<Option<RunRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(format!(
        "SELECT {RUN_COLUMNS} FROM sample_workday_runs \
         WHERE owner_user_id = $1 ORDER BY updated_at DESC LIMIT 1"
    ))
    .bind::<SqlUuid, _>(owner_user_id)
    .get_result::<RunRow>(&mut conn)
    .optional()
    .map_err(|error| pool_err(error))
}

pub(crate) fn owner_display_name(pool: &Pool, user_id: Uuid) -> String {
    let Ok(mut conn) = pool.get() else {
        return "Learner".to_string();
    };
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = Nullable<Text>)]
        username: Option<String>,
        #[diesel(sql_type = Nullable<Text>)]
        email: Option<String>,
    }
    sql_query("SELECT username::text AS username, email::text AS email FROM users WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(user_id)
        .get_result::<Row>(&mut conn)
        .optional()
        .ok()
        .flatten()
        .and_then(|row| row.username.or(row.email))
        .unwrap_or_else(|| "Learner".to_string())
}

pub(crate) fn owner_scope(pool: &Pool, user_id: Uuid) -> (Option<Uuid>, Option<Uuid>) {
    let Ok(mut conn) = pool.get() else {
        return (None, None);
    };
    #[derive(QueryableByName)]
    struct Row {
        #[diesel(sql_type = SqlUuid)]
        org_id: Uuid,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        branch_id: Option<Uuid>,
    }
    sql_query(
        "SELECT uo.org_id, b.id AS branch_id FROM user_organizations uo \
         LEFT JOIN branches b ON b.org_id = uo.org_id AND b.is_active = TRUE \
         WHERE uo.user_id = $1 ORDER BY uo.is_default DESC NULLS LAST, uo.joined_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<Row>(&mut conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| (Some(row.org_id), row.branch_id))
    .unwrap_or((None, None))
}

pub(crate) fn list_participants(pool: &Pool, run_id: Uuid) -> Result<Vec<ParticipantRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(format!(
        "SELECT {PARTICIPANT_COLUMNS} FROM sample_workday_participants \
         WHERE run_id = $1 ORDER BY role ASC"
    ))
    .bind::<SqlUuid, _>(run_id)
    .load::<ParticipantRow>(&mut conn)
    .map_err(|error| pool_err(error))
}


pub(crate) fn participant_secret_by_id(
    pool: &Pool,
    run_id: Uuid,
    participant_id: Uuid,
) -> Result<Option<ParticipantSecretRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "SELECT id, run_id, user_id, role, email, display_name, password_hash, \
         credential_version, credential_expires_at, active, revoked_at \
         FROM sample_workday_participants WHERE run_id = $1 AND id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<SqlUuid, _>(participant_id)
    .get_result::<ParticipantSecretRow>(&mut conn)
    .optional()
    .map_err(|error| pool_err(error))
}

pub(crate) fn create_run(
    pool: &Pool,
    owner_user_id: Uuid,
    template_id: &str,
    locale_code: &str,
    reference_date: &str,
    time_zone: &str,
    groups: &[String],
    bundle: &PackBundle,
) -> Result<RunRow, String> {
    let run_id = Uuid::new_v4();
    let (org_id, branch_id) = owner_scope(pool, owner_user_id);
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "INSERT INTO sample_workday_runs \
         (id, owner_user_id, source_org_id, source_branch_id, template_id, locale, \
          reference_date, time_zone, status, revision, enabled_groups, catalog_version, \
          catalog_sha256, pack_sha256, pack_bytes, pack_source, drive_mirror_status, \
          drive_prefix, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'preparing', 0, $9, $10, $11, $12, $13, $14, \
                 'pending', $15, NOW(), NOW())",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<SqlUuid, _>(owner_user_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .bind::<Text, _>(template_id)
    .bind::<Text, _>(locale_code)
    .bind::<Text, _>(reference_date)
    .bind::<Text, _>(time_zone)
    .bind::<Jsonb, _>(json!(groups))
    .bind::<Integer, _>(bundle.catalog_version)
    .bind::<Nullable<Text>, _>(bundle.catalog_sha256.as_deref())
    .bind::<Text, _>(bundle.pack_sha256.as_str())
    .bind::<BigInt, _>(bundle.pack_bytes)
    .bind::<Text, _>(bundle.pack_source.as_str())
    .bind::<Nullable<Text>, _>(Some(format!(
        "Sample/{}",
        run_short(run_id)
    )))
    .execute(&mut conn)
    .map_err(|error| format!("sample workday run insert failed: {error}"))?;
    drop(conn);
    load_run(pool, run_id)?.ok_or_else(|| "sample workday run was not persisted".to_string())
}

pub(crate) fn update_run_groups(
    pool: &Pool,
    run_id: Uuid,
    groups: &[String],
    bundle: &PackBundle,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_runs SET enabled_groups = $2, catalog_version = $3, \
         catalog_sha256 = $4, pack_sha256 = $5, pack_bytes = $6, pack_source = $7, \
         updated_at = NOW() WHERE id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Jsonb, _>(json!(groups))
    .bind::<Integer, _>(bundle.catalog_version)
    .bind::<Nullable<Text>, _>(bundle.catalog_sha256.as_deref())
    .bind::<Text, _>(bundle.pack_sha256.as_str())
    .bind::<BigInt, _>(bundle.pack_bytes)
    .bind::<Text, _>(bundle.pack_source.as_str())
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn update_run_locale(
    pool: &Pool,
    run_id: Uuid,
    locale_code: &str,
    bundle: &PackBundle,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_runs SET locale = $2, catalog_version = $3, catalog_sha256 = $4, \
         pack_sha256 = $5, pack_bytes = $6, pack_source = $7, updated_at = NOW() WHERE id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(locale_code)
    .bind::<Integer, _>(bundle.catalog_version)
    .bind::<Nullable<Text>, _>(bundle.catalog_sha256.as_deref())
    .bind::<Text, _>(bundle.pack_sha256.as_str())
    .bind::<BigInt, _>(bundle.pack_bytes)
    .bind::<Text, _>(bundle.pack_source.as_str())
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn mark_run_active(
    pool: &Pool,
    run_id: Uuid,
    revision: i64,
    mirror_status: &str,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_runs SET status = 'active', revision = $2, \
         drive_mirror_status = $3, last_error = NULL, activated_at = NOW(), \
         suspended_at = NULL, updated_at = NOW() WHERE id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<BigInt, _>(revision)
    .bind::<Text, _>(mirror_status)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn bump_run_revision(pool: &Pool, run_id: Uuid, revision: i64) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_runs SET revision = $2, updated_at = NOW() WHERE id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<BigInt, _>(revision)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn suspend_run(pool: &Pool, run_id: Uuid, reason: &str) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_runs SET status = 'suspended', last_error = $2, \
         suspended_at = NOW(), updated_at = NOW() WHERE id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(reason)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_sessions SET revoked_at = NOW() \
         WHERE run_id = $1 AND revoked_at IS NULL",
    )
    .bind::<SqlUuid, _>(run_id)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_participants SET active = FALSE, revoked_at = NOW(), \
         updated_at = NOW() WHERE run_id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn update_mirror_status(
    pool: &Pool,
    run_id: Uuid,
    status: &str,
    last_error: Option<&str>,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "UPDATE sample_workday_runs SET drive_mirror_status = $2, last_error = $3, \
         updated_at = NOW() WHERE id = $1",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(status)
    .bind::<Nullable<Text>, _>(last_error)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    Ok(())
}

pub(crate) fn delete_run_owned(pool: &Pool, run_id: Uuid, delete_run: bool) -> Result<(), String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    for statement in [
        "DELETE FROM sample_workday_sessions WHERE run_id = $1",
        "DELETE FROM sample_workday_records WHERE run_id = $1",
        "DELETE FROM sample_workday_drive_objects WHERE run_id = $1",
        "DELETE FROM sample_workday_originals WHERE run_id = $1",
        "DELETE FROM sample_workday_events WHERE run_id = $1",
    ] {
        sql_query(statement)
            .bind::<SqlUuid, _>(run_id)
            .execute(&mut conn)
            .map_err(|error| pool_err(error))?;
    }
    // Sample participants live only in the dedicated tables. No row in the
    // ordinary `users` table is created, changed or deleted for a run.
    sql_query("DELETE FROM sample_workday_participants WHERE run_id = $1")
        .bind::<SqlUuid, _>(run_id)
        .execute(&mut conn)
        .map_err(|error| pool_err(error))?;
    if delete_run {
        sql_query("DELETE FROM sample_workday_runs WHERE id = $1")
            .bind::<SqlUuid, _>(run_id)
            .execute(&mut conn)
            .map_err(|error| pool_err(error))?;
    }
    Ok(())
}

