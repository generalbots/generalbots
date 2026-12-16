//! Attempt row persistence and stage bookkeeping for resumable signup (#4230).

use chrono::{DateTime, Utc};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{
    Bool, Int4, Jsonb, Nullable, Text as SqlText, Timestamptz, Uuid as SqlUuid,
};
use diesel::{OptionalExtension, RunQueryDsl};
use uuid::Uuid;

use super::model::{
    SetupStage, SignupStatus, SignupStatusSnapshot, StageStatus, VerificationState,
};

pub(crate) const ATTEMPT_COLUMNS: &str = "id, idempotency_key, resume_token_hash, request_fingerprint, \
email, display_name, bot_name, bot_slug, bot_host, provider, offer, plan, template, locale, \
request_summary, status, verification_state, setup_stage, last_safe_error, support_reference, \
tenant_id, org_id, branch_id, bot_id, contact_id, subscription_id, invoice_id, workspace_id, \
directory_user_id, org_slug, bucket, provider_id, provider_slug, customer_account_id, \
first_bot_ready, ready_at, verified_at, notification_count, \
last_notification_at, resend_window_started_at, resend_count_in_window, refresh_count, retry_count, \
created_at, updated_at, expires_at, completed_at";

#[derive(Debug, Clone, QueryableByName)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct AttemptRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlText)]
    pub idempotency_key: String,
    #[diesel(sql_type = SqlText)]
    pub resume_token_hash: String,
    #[diesel(sql_type = SqlText)]
    pub request_fingerprint: String,
    #[diesel(sql_type = SqlText)]
    pub email: String,
    #[diesel(sql_type = SqlText)]
    pub display_name: String,
    #[diesel(sql_type = SqlText)]
    pub bot_name: String,
    #[diesel(sql_type = SqlText)]
    pub bot_slug: String,
    #[diesel(sql_type = SqlText)]
    pub bot_host: String,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub provider: Option<String>,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub offer: Option<String>,
    #[diesel(sql_type = SqlText)]
    pub plan: String,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub template: Option<String>,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub locale: Option<String>,
    #[diesel(sql_type = Jsonb)]
    pub request_summary: serde_json::Value,
    #[diesel(sql_type = SqlText)]
    pub status: String,
    #[diesel(sql_type = SqlText)]
    pub verification_state: String,
    #[diesel(sql_type = SqlText)]
    pub setup_stage: String,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub last_safe_error: Option<String>,
    #[diesel(sql_type = SqlText)]
    pub support_reference: String,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub tenant_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub org_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub branch_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub bot_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub contact_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub subscription_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub invoice_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub workspace_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub directory_user_id: Option<String>,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub org_slug: Option<String>,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub bucket: Option<String>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub provider_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlText>)]
    pub provider_slug: Option<String>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub customer_account_id: Option<Uuid>,
    #[diesel(sql_type = Bool)]
    pub first_bot_ready: bool,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub ready_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub verified_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Int4)]
    pub notification_count: i32,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub last_notification_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub resend_window_started_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Int4)]
    pub resend_count_in_window: i32,
    #[diesel(sql_type = Int4)]
    pub refresh_count: i32,
    #[diesel(sql_type = Int4)]
    pub retry_count: i32,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub updated_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    pub expires_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub completed_at: Option<DateTime<Utc>>,
}

impl AttemptRow {
    pub(crate) fn parsed_status(&self) -> SignupStatus {
        SignupStatus::parse(&self.status).unwrap_or(SignupStatus::Failed)
    }

    pub(crate) fn parsed_verification(&self) -> VerificationState {
        VerificationState::parse(&self.verification_state).unwrap_or(VerificationState::Unknown)
    }

    pub(crate) fn parsed_stage(&self) -> SetupStage {
        SetupStage::parse(&self.setup_stage).unwrap_or(SetupStage::Account)
    }

    pub(crate) fn snapshot(&self) -> SignupStatusSnapshot {
        SignupStatusSnapshot {
            status: self.parsed_status(),
            verification_state: self.parsed_verification(),
            setup_stage: self.parsed_stage(),
            first_bot_id: self.bot_id,
            plan: self.plan.clone(),
            request_summary: self.request_summary.clone(),
            support_reference: self.support_reference.clone(),
            last_safe_error: self.last_safe_error.clone(),
            expires_at: self.expires_at,
            completed_at: self.completed_at,
            refresh_count: self.refresh_count,
            last_notification_at: self.last_notification_at,
            resend_window_started_at: self.resend_window_started_at,
            resend_count_in_window: self.resend_count_in_window,
        }
    }
}

pub(crate) fn query_attempt(
    conn: &mut PgConnection,
    sql: &str,
    value: &str,
) -> Result<Option<AttemptRow>, String> {
    diesel::sql_query(sql)
        .bind::<SqlText, _>(value)
        .get_result::<AttemptRow>(conn)
        .optional()
        .map_err(|e| format!("signup attempt lookup: {e}"))
}

pub(crate) fn load_attempt_by_id(
    conn: &mut PgConnection,
    id: Uuid,
) -> Result<Option<AttemptRow>, String> {
    let sql = format!("SELECT {ATTEMPT_COLUMNS} FROM signup_attempts WHERE id = $1 LIMIT 1");
    diesel::sql_query(sql.as_str())
        .bind::<SqlUuid, _>(id)
        .get_result::<AttemptRow>(conn)
        .optional()
        .map_err(|e| format!("signup attempt lookup: {e}"))
}

pub(crate) fn load_attempt_by_resume_hash(
    conn: &mut PgConnection,
    resume_token_hash: &str,
) -> Result<Option<AttemptRow>, String> {
    let sql = format!(
        "SELECT {ATTEMPT_COLUMNS} FROM signup_attempts WHERE resume_token_hash = $1 LIMIT 1"
    );
    query_attempt(conn, &sql, resume_token_hash)
}

pub(crate) fn load_attempt_by_email(
    conn: &mut PgConnection,
    email: &str,
) -> Result<Option<AttemptRow>, String> {
    let sql = format!(
        "SELECT {ATTEMPT_COLUMNS} FROM signup_attempts \
         WHERE LOWER(email) = LOWER($1) AND status <> 'cancelled' \
         ORDER BY created_at DESC LIMIT 1"
    );
    query_attempt(conn, &sql, email)
}

pub(crate) fn load_attempt_by_idempotency_for_update(
    conn: &mut PgConnection,
    key: &str,
) -> Result<Option<AttemptRow>, String> {
    let sql = format!(
        "SELECT {ATTEMPT_COLUMNS} FROM signup_attempts WHERE idempotency_key = $1 FOR UPDATE"
    );
    query_attempt(conn, &sql, key)
}

pub(crate) fn load_attempt_by_email_for_update(
    conn: &mut PgConnection,
    email: &str,
) -> Result<Option<AttemptRow>, String> {
    let sql = format!(
        "SELECT {ATTEMPT_COLUMNS} FROM signup_attempts \
         WHERE LOWER(email) = LOWER($1) AND status <> 'cancelled' \
         ORDER BY created_at DESC LIMIT 1 FOR UPDATE"
    );
    query_attempt(conn, &sql, email)
}

pub(crate) fn save_attempt(conn: &mut PgConnection, row: &AttemptRow) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE signup_attempts SET \
         resume_token_hash = $2, status = $3, verification_state = $4, setup_stage = $5, \
         last_safe_error = $6, tenant_id = $7, org_id = $8, branch_id = $9, bot_id = $10, \
         contact_id = $11, subscription_id = $12, invoice_id = $13, workspace_id = $14, \
         directory_user_id = $15, org_slug = $16, bucket = $17, \
         provider_id = $18, provider_slug = $19, customer_account_id = $20, \
         first_bot_ready = $21, ready_at = $22, verified_at = $23, notification_count = $24, \
         last_notification_at = $25, resend_window_started_at = $26, resend_count_in_window = $27, \
         refresh_count = $28, retry_count = $29, updated_at = $30, expires_at = $31, \
         completed_at = $32 WHERE id = $1",
    )
    .bind::<SqlUuid, _>(row.id)
    .bind::<SqlText, _>(&row.resume_token_hash)
    .bind::<SqlText, _>(&row.status)
    .bind::<SqlText, _>(&row.verification_state)
    .bind::<SqlText, _>(&row.setup_stage)
    .bind::<Nullable<SqlText>, _>(row.last_safe_error.as_deref())
    .bind::<Nullable<SqlUuid>, _>(row.tenant_id)
    .bind::<Nullable<SqlUuid>, _>(row.org_id)
    .bind::<Nullable<SqlUuid>, _>(row.branch_id)
    .bind::<Nullable<SqlUuid>, _>(row.bot_id)
    .bind::<Nullable<SqlUuid>, _>(row.contact_id)
    .bind::<Nullable<SqlUuid>, _>(row.subscription_id)
    .bind::<Nullable<SqlUuid>, _>(row.invoice_id)
    .bind::<Nullable<SqlUuid>, _>(row.workspace_id)
    .bind::<Nullable<SqlText>, _>(row.directory_user_id.as_deref())
    .bind::<Nullable<SqlText>, _>(row.org_slug.as_deref())
    .bind::<Nullable<SqlText>, _>(row.bucket.as_deref())
    .bind::<Nullable<SqlUuid>, _>(row.provider_id)
    .bind::<Nullable<SqlText>, _>(row.provider_slug.as_deref())
    .bind::<Nullable<SqlUuid>, _>(row.customer_account_id)
    .bind::<Bool, _>(row.first_bot_ready)
    .bind::<Nullable<Timestamptz>, _>(row.ready_at)
    .bind::<Nullable<Timestamptz>, _>(row.verified_at)
    .bind::<Int4, _>(row.notification_count)
    .bind::<Nullable<Timestamptz>, _>(row.last_notification_at)
    .bind::<Nullable<Timestamptz>, _>(row.resend_window_started_at)
    .bind::<Int4, _>(row.resend_count_in_window)
    .bind::<Int4, _>(row.refresh_count)
    .bind::<Int4, _>(row.retry_count)
    .bind::<Timestamptz, _>(row.updated_at)
    .bind::<Timestamptz, _>(row.expires_at)
    .bind::<Nullable<Timestamptz>, _>(row.completed_at)
    .execute(conn)
    .map_err(|e| format!("signup attempt save: {e}"))?;
    Ok(())
}

pub(crate) fn start_stage(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    stage: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE signup_attempt_stages SET status = 'in_progress', attempts = attempts + 1, \
         started_at = COALESCE(started_at, $3), updated_at = $3, last_safe_error = NULL \
         WHERE attempt_id = $1 AND stage = $2 AND status NOT IN ('done', 'skipped')",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(stage)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup stage start: {e}"))?;
    Ok(())
}

pub(crate) fn finish_stage(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    stage: &str,
    status: StageStatus,
    error_code: Option<&str>,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE signup_attempt_stages SET status = $3, last_safe_error = $4, \
         completed_at = CASE WHEN $3 IN ('done', 'skipped') THEN $5 ELSE completed_at END, \
         updated_at = $5 WHERE attempt_id = $1 AND stage = $2",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(stage)
    .bind::<SqlText, _>(status.as_str())
    .bind::<Nullable<SqlText>, _>(error_code)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup stage finish: {e}"))?;
    Ok(())
}

#[derive(QueryableByName)]
struct StageStatusRow {
    #[diesel(sql_type = SqlText)]
    status: String,
}

pub(crate) fn stage_status(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    stage: &str,
) -> Result<Option<StageStatus>, String> {
    diesel::sql_query(
        "SELECT status FROM signup_attempt_stages WHERE attempt_id = $1 AND stage = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(stage)
    .get_result::<StageStatusRow>(conn)
    .optional()
    .map_err(|e| format!("signup stage lookup: {e}"))
    .map(|row| row.and_then(|r| StageStatus::parse(&r.status)))
}

pub(crate) fn release_reservation(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE signup_address_reservations SET status = 'released', expires_at = $2, \
         updated_at = $2 WHERE attempt_id = $1",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup reservation release: {e}"))?;
    Ok(())
}
