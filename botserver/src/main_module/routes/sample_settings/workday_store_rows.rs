//! Split persistence helpers for sample workday runs (#4244).

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{
    BigInt, Bool, Bytea, Integer, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid,
};
use serde_json::{json, Value};
use uuid::Uuid;

pub(crate) type Pool = botlib::db_pool::DbPool;

#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct RunRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub owner_user_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub source_org_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub source_branch_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    pub template_id: String,
    #[diesel(sql_type = Text)]
    pub locale: String,
    #[diesel(sql_type = Text)]
    pub reference_date: String,
    #[diesel(sql_type = Text)]
    pub time_zone: String,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = BigInt)]
    pub revision: i64,
    #[diesel(sql_type = Jsonb)]
    pub enabled_groups: Value,
    #[diesel(sql_type = Integer)]
    pub catalog_version: i32,
    #[diesel(sql_type = Nullable<Text>)]
    pub catalog_sha256: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub pack_sha256: Option<String>,
    #[diesel(sql_type = Nullable<BigInt>)]
    pub pack_bytes: Option<i64>,
    #[diesel(sql_type = Nullable<Text>)]
    pub pack_source: Option<String>,
    #[diesel(sql_type = Text)]
    pub drive_mirror_status: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub drive_prefix: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub last_error: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub activated_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub suspended_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct ParticipantRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub run_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub user_id: Uuid,
    #[diesel(sql_type = Text)]
    pub role: String,
    #[diesel(sql_type = Text)]
    pub alias: String,
    #[diesel(sql_type = Text)]
    pub email: String,
    #[diesel(sql_type = Text)]
    pub display_name: String,
    #[diesel(sql_type = Text)]
    pub job_title: String,
    #[diesel(sql_type = Integer)]
    pub credential_version: i32,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub credential_issued_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub credential_expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub credential_revealed_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Bool)]
    pub active: bool,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub revoked_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct ParticipantSecretRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub run_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub user_id: Uuid,
    #[diesel(sql_type = Text)]
    pub role: String,
    #[diesel(sql_type = Text)]
    pub email: String,
    #[diesel(sql_type = Text)]
    pub display_name: String,
    #[diesel(sql_type = Text)]
    pub password_hash: String,
    #[diesel(sql_type = Integer)]
    pub credential_version: i32,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub credential_expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Bool)]
    pub active: bool,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct DriveObjectRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub run_id: Uuid,
    #[diesel(sql_type = Text)]
    pub path: String,
    #[diesel(sql_type = Text)]
    pub folder: String,
    #[diesel(sql_type = Text)]
    pub filename: String,
    #[diesel(sql_type = Text)]
    pub group_id: String,
    #[diesel(sql_type = Text)]
    pub mime_type: String,
    #[diesel(sql_type = BigInt)]
    pub size: i64,
    #[diesel(sql_type = Text)]
    pub sha256: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub original_sha256: Option<String>,
    #[diesel(sql_type = Integer)]
    pub version: i32,
    #[diesel(sql_type = Nullable<Text>)]
    pub drive_bucket: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    pub drive_key: Option<String>,
    #[diesel(sql_type = Bool)]
    pub drive_mirrored: bool,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub updated_by_user_id: Option<Uuid>,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct DriveContentRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub path: String,
    #[diesel(sql_type = Text)]
    pub filename: String,
    #[diesel(sql_type = Text)]
    pub mime_type: String,
    #[diesel(sql_type = Text)]
    pub sha256: String,
    #[diesel(sql_type = Integer)]
    pub version: i32,
    #[diesel(sql_type = Bytea)]
    pub content: Vec<u8>,
}


#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct RecordRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub run_id: Uuid,
    #[diesel(sql_type = Text)]
    pub app_id: String,
    #[diesel(sql_type = Text)]
    pub group_id: String,
    #[diesel(sql_type = Text)]
    pub record_key: String,
    #[diesel(sql_type = Text)]
    pub record_type: String,
    #[diesel(sql_type = Jsonb)]
    pub payload: Value,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub owner_participant_id: Option<Uuid>,
    #[diesel(sql_type = Integer)]
    pub version: i32,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, QueryableByName)]
pub(crate) struct EventRow {
    #[diesel(sql_type = BigInt)]
    pub id: i64,
    #[diesel(sql_type = SqlUuid)]
    pub run_id: Uuid,
    #[diesel(sql_type = BigInt)]
    pub revision: i64,
    #[diesel(sql_type = Text)]
    pub kind: String,
    #[diesel(sql_type = Jsonb)]
    pub app_ids: Value,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub actor_user_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub actor_participant_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    pub idempotency_key: Option<String>,
    #[diesel(sql_type = Jsonb)]
    pub payload: Value,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
}

pub(crate) const RUN_COLUMNS: &str = "id, owner_user_id, source_org_id, source_branch_id, template_id, locale, \
    reference_date, time_zone, status, revision, enabled_groups, catalog_version, catalog_sha256, \
    pack_sha256, pack_bytes, pack_source, drive_mirror_status, drive_prefix, last_error, \
    created_at, updated_at, activated_at, suspended_at";

pub(crate) const PARTICIPANT_COLUMNS: &str = "id, run_id, user_id, role, alias, email, display_name, job_title, \
    credential_version, credential_issued_at, credential_expires_at, credential_revealed_at, \
    active, revoked_at, created_at, updated_at";

pub(crate) const DRIVE_COLUMNS: &str = "id, run_id, path, folder, filename, group_id, mime_type, size, sha256, \
    original_sha256, version, drive_bucket, drive_key, drive_mirrored, updated_by_user_id, \
    created_at, updated_at";

pub(crate) const RECORD_COLUMNS: &str = "id, run_id, app_id, group_id, record_key, record_type, payload, \
    owner_participant_id, version, created_at, updated_at";

pub(crate) fn pool_err(error: impl std::fmt::Display) -> String {
    format!("sample workday storage unavailable: {error}")
}

pub(crate) fn run_short(run_id: Uuid) -> String {
    run_id.to_string().chars().take(8).collect()
}

pub(crate) fn participant_email(run_id: Uuid, role: &str) -> String {
    format!("{role}@run-{}.sample.invalid", run_short(run_id))
}

pub(crate) fn learner_email(run_id: Uuid) -> String {
    format!("learner@run-{}.sample.invalid", run_short(run_id))
}


pub(crate) fn insert_event(
    conn: &mut PgConnection,
    run_id: Uuid,
    revision: i64,
    kind: &str,
    app_ids: &[String],
    actor_user_id: Option<Uuid>,
    actor_participant_id: Option<Uuid>,
    idempotency_key: Option<&str>,
    payload: &Value,
) -> Result<(), String> {
    sql_query(
        "INSERT INTO sample_workday_events \
         (run_id, revision, kind, app_ids, actor_user_id, actor_participant_id, idempotency_key, payload) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<BigInt, _>(revision)
    .bind::<Text, _>(kind)
    .bind::<Jsonb, _>(json!(app_ids))
    .bind::<Nullable<SqlUuid>, _>(actor_user_id)
    .bind::<Nullable<SqlUuid>, _>(actor_participant_id)
    .bind::<Nullable<Text>, _>(idempotency_key)
    .bind::<Jsonb, _>(payload)
    .execute(conn)
    .map_err(|error| format!("sample workday event insert failed: {error}"))?;
    Ok(())
}

pub(crate) fn event_exists_for_idempotency(
    conn: &mut PgConnection,
    run_id: Uuid,
    key: &str,
) -> Result<bool, String> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    let count = sql_query(
        "SELECT count(*)::bigint AS n FROM sample_workday_events \
         WHERE run_id = $1 AND idempotency_key = $2",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(key)
    .get_result::<CountRow>(conn)
    .map_err(|error| pool_err(error))?
    .n;
    Ok(count > 0)
}

pub(crate) fn list_events_since(
    pool: &Pool,
    run_id: Uuid,
    after_id: i64,
) -> Result<Vec<EventRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    sql_query(
        "SELECT id, run_id, revision, kind, app_ids, actor_user_id, actor_participant_id, \
         idempotency_key, payload, created_at FROM sample_workday_events \
         WHERE run_id = $1 AND id > $2 ORDER BY id ASC LIMIT 200",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<BigInt, _>(after_id)
    .load::<EventRow>(&mut conn)
    .map_err(|error| pool_err(error))
}

