//! Idempotent run/delivery/notification persistence for scheduled reports (#4841).

use botcore::shared::utils::DbPool;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Integer, Text, Uuid as SqlUuid};
use uuid::Uuid;

use super::store::{IdRow, ScheduleRecord};

#[derive(QueryableByName)]
struct IdUuidRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

pub fn find_run_storage_key(
    pool: &DbPool,
    run_id: &str,
    sheet_id: &str,
) -> Result<Option<String>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "SELECT pdf_storage_key AS id FROM sheet_report_runs \
         WHERE id::text = $1 AND sheet_id = $2 LIMIT 1",
    )
    .bind::<Text, _>(run_id)
    .bind::<Text, _>(sheet_id)
    .get_result::<IdRow>(&mut conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .map_err(|e| format!("find report run pdf: {e}"))
}

pub fn find_run_id(pool: &DbPool, occurrence_key: &str) -> Result<Option<uuid::Uuid>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query("SELECT id FROM sheet_report_runs WHERE occurrence_key = $1 LIMIT 1")
        .bind::<Text, _>(occurrence_key)
        .get_result::<IdUuidRow>(&mut conn)
        .optional()
        .map(|row| row.map(|r| r.id))
        .map_err(|e| format!("find report run: {e}"))
}

pub struct NewRun<'a> {
    pub schedule: &'a ScheduleRecord,
    pub occurrence_key: &'a str,
    pub actor_id: &'a str,
    pub due_ms: i64,
    pub pdf_sha256: &'a str,
    pub pdf_bytes: i32,
    pub pdf_storage_key: &'a str,
    pub delivery_json: &'a str,
    pub audit_json: &'a str,
    pub result_ref: &'a str,
}

pub fn insert_run(pool: &DbPool, run: &NewRun<'_>) -> Result<Option<uuid::Uuid>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let recipients = serde_json::to_string(&run.schedule.recipients).unwrap_or_else(|_| "[]".to_string());
    diesel::sql_query(
        "INSERT INTO sheet_report_runs \
         (schedule_id, sheet_id, owner_id, policy_id, actor_id, occurrence_key, \
          idempotency_key, due_ms, status, pdf_sha256, pdf_bytes, pdf_storage_key, \
          recipients_json, delivery_json, audit_json, result_ref, claimed_by, completed_at) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'delivered',$9,$10,$11,$12,$13,$14,$15,$16,NOW()) \
         ON CONFLICT (occurrence_key) DO NOTHING RETURNING id",
    )
    .bind::<Text, _>(&run.schedule.id)
    .bind::<Text, _>(&run.schedule.sheet_id)
    .bind::<Text, _>(&run.schedule.owner_id)
    .bind::<Text, _>(&run.schedule.id)
    .bind::<Text, _>(run.actor_id)
    .bind::<Text, _>(run.occurrence_key)
    .bind::<Text, _>(run.occurrence_key)
    .bind::<BigInt, _>(run.due_ms)
    .bind::<Text, _>(run.pdf_sha256)
    .bind::<Integer, _>(run.pdf_bytes)
    .bind::<Text, _>(run.pdf_storage_key)
    .bind::<Text, _>(recipients)
    .bind::<Text, _>(run.delivery_json)
    .bind::<Text, _>(run.audit_json)
    .bind::<Text, _>(run.result_ref)
    .bind::<Text, _>("sheet-report-worker")
    .get_result::<IdUuidRow>(&mut conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .map_err(|e| format!("insert report run: {e}"))
}

pub fn insert_delivery(
    pool: &DbPool,
    run_id: uuid::Uuid,
    schedule: &ScheduleRecord,
    occurrence_key: &str,
    channel: &str,
    recipient: &str,
    status: &str,
    detail: &str,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "INSERT INTO sheet_report_delivery_records \
         (run_id, schedule_id, sheet_id, occurrence_key, channel, recipient, status, detail) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8) \
         ON CONFLICT (occurrence_key, channel, recipient) DO NOTHING",
    )
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(&schedule.id)
    .bind::<Text, _>(&schedule.sheet_id)
    .bind::<Text, _>(occurrence_key)
    .bind::<Text, _>(channel)
    .bind::<Text, _>(recipient)
    .bind::<Text, _>(status)
    .bind::<Text, _>(detail)
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|e| format!("insert report delivery: {e}"))
}

pub fn insert_communication_log(
    pool: &DbPool,
    id: &str,
    recipient: &str,
    subject: &str,
    status: &str,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "INSERT INTO communication_logs \
         (id, user_id, bot_id, message_id, recipient, subject, status, timestamp, type) \
         VALUES ($1, NULL, NULL, $1, $2, $3, $4, NOW(), 'email') \
         ON CONFLICT (id) DO NOTHING",
    )
    .bind::<Text, _>(id)
    .bind::<Text, _>(recipient)
    .bind::<Text, _>(subject)
    .bind::<Text, _>(status)
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|e| format!("insert report communication log: {e}"))
}

pub fn find_active_user(pool: &DbPool, email: &str) -> Result<Option<uuid::Uuid>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "SELECT id FROM users WHERE lower(btrim(email)) = lower(btrim($1)) \
         AND is_active = true ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<Text, _>(email)
    .get_result::<IdUuidRow>(&mut conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .map_err(|e| format!("find report recipient: {e}"))
}

pub fn insert_notification(
    pool: &DbPool,
    user_id: uuid::Uuid,
    title: &str,
    body: &str,
    sheet_id: &str,
    occurrence_key: &str,
    actor_id: &str,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let resource_id = format!("{sheet_id}#{occurrence_key}");
    let deep = serde_json::json!({ "id": sheet_id }).to_string();
    diesel::sql_query(
        "INSERT INTO user_notifications \
         (user_id, org_id, kind, resource_type, resource_id, title, body, deep_app, \
          deep_params, actor_id) \
         VALUES ($1, NULL, 'sheet_report', 'sheet', $2, $3, $4, 'sheet', $5::jsonb, $6) \
         ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(user_id)
    .bind::<Text, _>(&resource_id)
    .bind::<Text, _>(title)
    .bind::<Text, _>(body)
    .bind::<Text, _>(deep)
    .bind::<Text, _>(actor_id)
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|e| format!("insert report notification: {e}"))
}
