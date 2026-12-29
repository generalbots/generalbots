//! PostgreSQL store for scheduled workbook PDF reports (#4841).
//!
//! Uses the process-wide pool and raw Diesel SQL like the shared-sheet ACL
//! resolver in `botsheet-core`; `table!` declarations live only in `botschema`.

use botcore::shared::utils::DbPool;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::Value;

pub const SCHEDULE_COLUMNS: &str = "id, sheet_id, owner_id, created_by, created_by_name, name, \
     source_range, format, frequency, time_of_day, day_of_week, day_of_month, timezone, \
     recipients_json, acl_json, enabled, skipped_policy, repeated_policy, next_run_ms, \
     created_at, updated_at";

#[derive(Debug, Clone, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct ScheduleRow {
    #[diesel(sql_type = Text)]
    pub id: String,
    #[diesel(sql_type = Text)]
    pub sheet_id: String,
    #[diesel(sql_type = Text)]
    pub owner_id: String,
    #[diesel(sql_type = Text)]
    pub created_by: String,
    #[diesel(sql_type = Text)]
    pub created_by_name: String,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Text)]
    pub source_range: String,
    #[diesel(sql_type = Text)]
    pub format: String,
    #[diesel(sql_type = Text)]
    pub frequency: String,
    #[diesel(sql_type = Text)]
    pub time_of_day: String,
    #[diesel(sql_type = Nullable<Integer>)]
    pub day_of_week: Option<i32>,
    #[diesel(sql_type = Nullable<Integer>)]
    pub day_of_month: Option<i32>,
    #[diesel(sql_type = Text)]
    pub timezone: String,
    #[diesel(sql_type = Text)]
    pub recipients_json: String,
    #[diesel(sql_type = Text)]
    pub acl_json: String,
    #[diesel(sql_type = Bool)]
    pub enabled: bool,
    #[diesel(sql_type = Text)]
    pub skipped_policy: String,
    #[diesel(sql_type = Text)]
    pub repeated_policy: String,
    #[diesel(sql_type = BigInt)]
    pub next_run_ms: i64,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone)]
pub struct ScheduleRecord {
    pub id: String,
    pub sheet_id: String,
    pub owner_id: String,
    pub created_by: String,
    pub created_by_name: String,
    pub name: String,
    pub source_range: String,
    pub format: String,
    pub frequency: String,
    pub time_of_day: String,
    pub day_of_week: Option<i32>,
    pub day_of_month: Option<i32>,
    pub timezone: String,
    pub recipients: Vec<String>,
    pub acl: Value,
    pub enabled: bool,
    pub skipped_policy: String,
    pub repeated_policy: String,
    pub next_run_ms: i64,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

impl ScheduleRow {
    pub fn into_record(self) -> ScheduleRecord {
        let recipients: Vec<String> = serde_json::from_str(&self.recipients_json).unwrap_or_default();
        let acl: Value = serde_json::from_str(&self.acl_json).unwrap_or_else(|_| serde_json::json!({}));
        ScheduleRecord {
            id: self.id,
            sheet_id: self.sheet_id,
            owner_id: self.owner_id,
            created_by: self.created_by,
            created_by_name: self.created_by_name,
            name: self.name,
            source_range: self.source_range,
            format: self.format,
            frequency: self.frequency,
            time_of_day: self.time_of_day,
            day_of_week: self.day_of_week,
            day_of_month: self.day_of_month,
            timezone: self.timezone,
            recipients,
            acl,
            enabled: self.enabled,
            skipped_policy: self.skipped_policy,
            repeated_policy: self.repeated_policy,
            next_run_ms: self.next_run_ms,
            created_at: self.created_at,
            updated_at: self.updated_at,
        }
    }
}

#[derive(QueryableByName)]
pub(super) struct IdRow {
    #[diesel(sql_type = Text)]
    pub(super) id: String,
}

pub fn pool() -> Result<DbPool, String> {
    botcore::shared::utils::pool()
        .map(|pool| pool.clone())
        .map_err(|(_, message)| message)
}

pub fn list_for_sheet(pool: &DbPool, sheet_id: &str) -> Result<Vec<ScheduleRecord>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let sql = format!(
        "SELECT {SCHEDULE_COLUMNS} FROM sheet_report_schedules \
         WHERE sheet_id = $1 ORDER BY created_at ASC"
    );
    let rows = diesel::sql_query(sql)
        .bind::<Text, _>(sheet_id)
        .load::<ScheduleRow>(&mut conn)
        .map_err(|e| format!("list report schedules: {e}"))?;
    Ok(rows.into_iter().map(ScheduleRow::into_record).collect())
}

pub fn list_due(
    pool: &DbPool,
    now_ms: i64,
    sheet_id: Option<&str>,
) -> Result<Vec<ScheduleRecord>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let sql = format!(
        "SELECT {SCHEDULE_COLUMNS} FROM sheet_report_schedules \
         WHERE enabled = TRUE AND next_run_ms <= $1 \
           AND ($2::text IS NULL OR sheet_id = $2) \
         ORDER BY next_run_ms ASC LIMIT 25"
    );
    let rows = diesel::sql_query(sql)
        .bind::<BigInt, _>(now_ms)
        .bind::<Nullable<Text>, _>(sheet_id)
        .load::<ScheduleRow>(&mut conn)
        .map_err(|e| format!("query due report schedules: {e}"))?;
    Ok(rows.into_iter().map(ScheduleRow::into_record).collect())
}

pub fn get(pool: &DbPool, id: &str) -> Result<Option<ScheduleRecord>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let sql = format!("SELECT {SCHEDULE_COLUMNS} FROM sheet_report_schedules WHERE id = $1");
    let row = diesel::sql_query(sql)
        .bind::<Text, _>(id)
        .get_result::<ScheduleRow>(&mut conn)
        .optional()
        .map_err(|e| format!("get report schedule: {e}"))?;
    Ok(row.map(ScheduleRow::into_record))
}

pub fn find_id_by_name(
    pool: &DbPool,
    sheet_id: &str,
    name: &str,
) -> Result<Option<String>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    let sql = "SELECT id FROM sheet_report_schedules \
               WHERE sheet_id = $1 AND lower(btrim(name)) = lower(btrim($2)) LIMIT 1";
    let row = diesel::sql_query(sql)
        .bind::<Text, _>(sheet_id)
        .bind::<Text, _>(name)
        .get_result::<IdRow>(&mut conn)
        .optional()
        .map_err(|e| format!("find report schedule by name: {e}"))?;
    Ok(row.map(|row| row.id))
}

pub fn upsert(pool: &DbPool, record: &ScheduleRecord) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "INSERT INTO sheet_report_schedules \
         (id, sheet_id, owner_id, created_by, created_by_name, name, source_range, format, \
          frequency, time_of_day, day_of_week, day_of_month, timezone, recipients_json, \
          acl_json, enabled, skipped_policy, repeated_policy, next_run_ms) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19) \
         ON CONFLICT (id) DO UPDATE SET \
           sheet_id = EXCLUDED.sheet_id, owner_id = EXCLUDED.owner_id, \
           created_by = EXCLUDED.created_by, created_by_name = EXCLUDED.created_by_name, \
           name = EXCLUDED.name, source_range = EXCLUDED.source_range, \
           format = EXCLUDED.format, frequency = EXCLUDED.frequency, \
           time_of_day = EXCLUDED.time_of_day, day_of_week = EXCLUDED.day_of_week, \
           day_of_month = EXCLUDED.day_of_month, timezone = EXCLUDED.timezone, \
           recipients_json = EXCLUDED.recipients_json, acl_json = EXCLUDED.acl_json, \
           enabled = EXCLUDED.enabled, skipped_policy = EXCLUDED.skipped_policy, \
           repeated_policy = EXCLUDED.repeated_policy, next_run_ms = EXCLUDED.next_run_ms, \
           updated_at = NOW()",
    )
    .bind::<Text, _>(&record.id)
    .bind::<Text, _>(&record.sheet_id)
    .bind::<Text, _>(&record.owner_id)
    .bind::<Text, _>(&record.created_by)
    .bind::<Text, _>(&record.created_by_name)
    .bind::<Text, _>(&record.name)
    .bind::<Text, _>(&record.source_range)
    .bind::<Text, _>(&record.format)
    .bind::<Text, _>(&record.frequency)
    .bind::<Text, _>(&record.time_of_day)
    .bind::<Nullable<Integer>, _>(record.day_of_week)
    .bind::<Nullable<Integer>, _>(record.day_of_month)
    .bind::<Text, _>(&record.timezone)
    .bind::<Text, _>(serde_json::to_string(&record.recipients).unwrap_or_else(|_| "[]".to_string()))
    .bind::<Text, _>(serde_json::to_string(&record.acl).unwrap_or_else(|_| "{}".to_string()))
    .bind::<Bool, _>(record.enabled)
    .bind::<Text, _>(&record.skipped_policy)
    .bind::<Text, _>(&record.repeated_policy)
    .bind::<BigInt, _>(record.next_run_ms)
    .execute(&mut conn)
    .map_err(|e| format!("upsert report schedule: {e}"))?;
    Ok(())
}

pub fn delete(pool: &DbPool, id: &str, sheet_id: &str) -> Result<u64, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query("DELETE FROM sheet_report_schedules WHERE id = $1 AND sheet_id = $2")
        .bind::<Text, _>(id)
        .bind::<Text, _>(sheet_id)
        .execute(&mut conn)
        .map(|count| count as u64)
        .map_err(|e| format!("delete report schedule: {e}"))
}

pub fn delete_for_sheet(pool: &DbPool, sheet_id: &str) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    for table in [
        "sheet_report_audit_entries",
        "sheet_report_delivery_records",
        "sheet_report_runs",
        "sheet_report_schedules",
    ] {
        let sql = format!("DELETE FROM {table} WHERE sheet_id = $1");
        diesel::sql_query(sql)
            .bind::<Text, _>(sheet_id)
            .execute(&mut conn)
            .map_err(|e| format!("delete {table} for sheet: {e}"))?;
    }
    Ok(())
}

pub fn update_next_run(pool: &DbPool, id: &str, next_run_ms: i64) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "UPDATE sheet_report_schedules SET next_run_ms = $2, updated_at = NOW() WHERE id = $1",
    )
    .bind::<Text, _>(id)
    .bind::<BigInt, _>(next_run_ms)
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|e| format!("update next_run_ms: {e}"))
}

pub fn disable(pool: &DbPool, id: &str) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "UPDATE sheet_report_schedules SET enabled = FALSE, updated_at = NOW() WHERE id = $1",
    )
    .bind::<Text, _>(id)
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|e| format!("disable report schedule: {e}"))
}

pub fn record_audit(
    pool: &DbPool,
    schedule: &ScheduleRecord,
    occurrence_key: &str,
    actor_id: &str,
    action: &str,
    detail: &Value,
) -> Result<(), String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "INSERT INTO sheet_report_audit_entries \
         (schedule_id, sheet_id, occurrence_key, owner_id, actor_id, action, detail_json) \
         VALUES ($1,$2,$3,$4,$5,$6,$7) \
         ON CONFLICT (occurrence_key, action) DO NOTHING",
    )
    .bind::<Text, _>(&schedule.id)
    .bind::<Text, _>(&schedule.sheet_id)
    .bind::<Text, _>(occurrence_key)
    .bind::<Text, _>(&schedule.owner_id)
    .bind::<Text, _>(actor_id)
    .bind::<Text, _>(action)
    .bind::<Text, _>(serde_json::to_string(detail).unwrap_or_else(|_| "{}".to_string()))
    .execute(&mut conn)
    .map(|_| ())
    .map_err(|e| format!("insert report audit: {e}"))
}

#[derive(Debug, Clone, QueryableByName, serde::Serialize)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct RunRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: uuid::Uuid,
    #[diesel(sql_type = Text)]
    pub schedule_id: String,
    #[diesel(sql_type = Text)]
    pub sheet_id: String,
    #[diesel(sql_type = Text)]
    pub owner_id: String,
    #[diesel(sql_type = Text)]
    pub occurrence_key: String,
    #[diesel(sql_type = BigInt)]
    pub due_ms: i64,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = Text)]
    pub pdf_sha256: String,
    #[diesel(sql_type = Integer)]
    pub pdf_bytes: i32,
    #[diesel(sql_type = Text)]
    pub pdf_storage_key: String,
    #[diesel(sql_type = Text)]
    pub recipients_json: String,
    #[diesel(sql_type = Text)]
    pub delivery_json: String,
    #[diesel(sql_type = Text)]
    pub audit_json: String,
    #[diesel(sql_type = Text)]
    pub result_ref: String,
    #[diesel(sql_type = Text)]
    pub error: String,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub completed_at: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Debug, Clone, QueryableByName, serde::Serialize)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct DeliveryRow {
    #[diesel(sql_type = Text)]
    pub channel: String,
    #[diesel(sql_type = Text)]
    pub recipient: String,
    #[diesel(sql_type = Text)]
    pub status: String,
    #[diesel(sql_type = Text)]
    pub detail: String,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, QueryableByName, serde::Serialize)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct AuditRow {
    #[diesel(sql_type = Text)]
    pub occurrence_key: String,
    #[diesel(sql_type = Text)]
    pub action: String,
    #[diesel(sql_type = Text)]
    pub detail_json: String,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: chrono::DateTime<chrono::Utc>,
}

pub fn list_runs(pool: &DbPool, sheet_id: &str, limit: i64) -> Result<Vec<RunRow>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "SELECT id, schedule_id, sheet_id, owner_id, occurrence_key, due_ms, status, \
                pdf_sha256, pdf_bytes, pdf_storage_key, recipients_json, delivery_json, \
                audit_json, result_ref, error, created_at, completed_at \
         FROM sheet_report_runs WHERE sheet_id = $1 \
         ORDER BY created_at DESC LIMIT $2",
    )
    .bind::<Text, _>(sheet_id)
    .bind::<BigInt, _>(limit.clamp(1, 100))
    .load::<RunRow>(&mut conn)
    .map_err(|e| format!("list report runs: {e}"))
}

pub fn list_deliveries(pool: &DbPool, sheet_id: &str) -> Result<Vec<DeliveryRow>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "SELECT channel, recipient, status, detail, created_at \
         FROM sheet_report_delivery_records WHERE sheet_id = $1 \
         ORDER BY created_at DESC LIMIT 200",
    )
    .bind::<Text, _>(sheet_id)
    .load::<DeliveryRow>(&mut conn)
    .map_err(|e| format!("list report deliveries: {e}"))
}

pub fn list_audit(pool: &DbPool, sheet_id: &str) -> Result<Vec<AuditRow>, String> {
    let mut conn = pool.get().map_err(|e| format!("db pool: {e}"))?;
    diesel::sql_query(
        "SELECT occurrence_key, action, detail_json, created_at \
         FROM sheet_report_audit_entries WHERE sheet_id = $1 \
         ORDER BY created_at DESC LIMIT 200",
    )
    .bind::<Text, _>(sheet_id)
    .load::<AuditRow>(&mut conn)
    .map_err(|e| format!("list report audit: {e}"))
}

