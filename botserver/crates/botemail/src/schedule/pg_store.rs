//! PostgreSQL storage for #3805 — one claim, one send.
//!
//! The table is `scheduled_emails` (migration 6.9.70 adds the composer columns
//! and the claim marker). The claim is a single data-modifying CTE: the inner
//! `SELECT … FOR UPDATE SKIP LOCKED` locks the rows a worker takes, the outer
//! `UPDATE` stamps `claimed_at`/`claimed_by`. A second worker running at the
//! same moment either skips the locked row or finds `claimed_at` already set,
//! so the same job is never handed to two sends.

use std::sync::Arc;

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Text, Timestamptz, Uuid as DieselUuid};
use uuid::Uuid;

use super::{
    NewScheduledEmail, ScheduleReceipt, ScheduleStore, ScheduledJob, CLAIM_TIMEOUT_MINUTES,
};
use crate::models::{workspace_ids, DbPool, GetDefaultBotFn};

/// A `scheduled_emails` row read back for delivery.
#[derive(Debug, QueryableByName)]
struct ClaimRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    user_id: Uuid,
    #[diesel(sql_type = DieselUuid)]
    account_id: Uuid,
    #[diesel(sql_type = Text)]
    to_addresses: String,
    #[diesel(sql_type = Nullable<Text>)]
    cc_addresses: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    bcc_addresses: Option<String>,
    #[diesel(sql_type = Text)]
    subject: String,
    #[diesel(sql_type = Text)]
    body: String,
    #[diesel(sql_type = Bool)]
    is_html: bool,
    #[diesel(sql_type = Nullable<Text>)]
    attachments_json: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    in_reply_to: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    references_header: Option<String>,
    #[diesel(sql_type = Bool)]
    track_opens: bool,
    #[diesel(sql_type = Bool)]
    tracking_disclosure: bool,
    #[diesel(sql_type = Bool)]
    notify_opens: bool,
    #[diesel(sql_type = Integer)]
    attempts: i32,
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = DieselUuid)]
    id: Uuid,
}

/// PostgreSQL-backed scheduling table.
pub(crate) struct PgScheduleStore {
    pool: Arc<DbPool>,
    /// Identifies this worker in `claimed_by`, so a stuck claim is traceable.
    worker_id: Uuid,
}

impl PgScheduleStore {
    pub(crate) fn new(pool: Arc<DbPool>) -> Self {
        Self {
            pool,
            worker_id: Uuid::new_v4(),
        }
    }

    /// Persist an accepted schedule and return its id. The workspace ids come
    /// from the caller's branch (`workspace_ids`), never from the payload.
    pub(crate) fn insert(
        &self,
        default_bot: &GetDefaultBotFn,
        job: &NewScheduledEmail,
    ) -> Result<ScheduleReceipt, String> {
        let mut conn = self
            .pool
            .get()
            .map_err(|error| format!("database pool unavailable: {error}"))?;
        let (branch_id, bot_id) = workspace_ids(&mut conn, default_bot)?;

        let id = diesel::sql_query(
            "INSERT INTO scheduled_emails (\
                 user_id, bot_id, branch_id, account_id, to_addresses, cc_addresses, \
                 bcc_addresses, subject, body_html, body_plain, attachments_json, \
                 scheduled_at, status, retry_count, is_html, track_opens, \
                 tracking_disclosure, notify_opens, in_reply_to, references_header\
             ) VALUES (\
                 $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, \
                 'pending', 0, $13, $14, $15, $16, $17, $18\
             ) RETURNING id",
        )
        .bind::<DieselUuid, _>(job.user_id)
        .bind::<DieselUuid, _>(bot_id)
        .bind::<DieselUuid, _>(branch_id)
        .bind::<DieselUuid, _>(job.account_id)
        .bind::<Text, _>(&job.to)
        .bind::<Nullable<Text>, _>(job.cc.as_deref())
        .bind::<Nullable<Text>, _>(job.bcc.as_deref())
        .bind::<Text, _>(&job.subject)
        .bind::<Text, _>(&job.body)
        .bind::<Nullable<Text>, _>(if job.is_html {
            None
        } else {
            Some(job.body.as_str())
        })
        .bind::<Text, _>(&job.attachments_json)
        .bind::<Timestamptz, _>(job.scheduled_at)
        .bind::<Bool, _>(job.is_html)
        .bind::<Bool, _>(job.track_opens)
        .bind::<Bool, _>(job.tracking_disclosure)
        .bind::<Bool, _>(job.notify_opens)
        .bind::<Nullable<Text>, _>(job.in_reply_to.as_deref())
        .bind::<Nullable<Text>, _>(job.references.as_deref())
        .get_result::<IdRow>(&mut conn)
        .map_err(|error| format!("could not store the scheduled message: {error}"))?;

        Ok(ScheduleReceipt {
            id: id.id,
            scheduled_at: Some(job.scheduled_at),
            status: "pending".to_string(),
        })
    }
}

impl ScheduleStore for PgScheduleStore {
    fn claim_due(&self, now: DateTime<Utc>, limit: i64) -> Result<Vec<ScheduledJob>, String> {
        let mut conn = self
            .pool
            .get()
            .map_err(|error| format!("database pool unavailable: {error}"))?;

        let limit = limit.clamp(1, 500);
        let rows = diesel::sql_query(
            "UPDATE scheduled_emails SET claimed_at = $2, claimed_by = $1, \
                     retry_count = COALESCE(retry_count, 0) + 1 \
             WHERE id IN ( \
                 SELECT id FROM scheduled_emails \
                 WHERE status = 'pending' \
                   AND account_id IS NOT NULL \
                   AND scheduled_at <= $2 \
                   AND (claimed_at IS NULL \
                        OR claimed_at < $2 - make_interval(mins => $3::int)) \
                 ORDER BY scheduled_at \
                 LIMIT $4 \
                 FOR UPDATE SKIP LOCKED ) \
             RETURNING id, user_id, account_id, to_addresses, cc_addresses, \
                 bcc_addresses, subject, \
                 CASE WHEN is_html THEN body_html \
                      ELSE COALESCE(body_plain, body_html) \
                 END AS body, \
                 is_html, attachments_json, in_reply_to, references_header, \
                 track_opens, tracking_disclosure, notify_opens, \
                 COALESCE(retry_count, 0) AS attempts",
        )
        .bind::<DieselUuid, _>(self.worker_id)
        .bind::<Timestamptz, _>(now)
        .bind::<Integer, _>(CLAIM_TIMEOUT_MINUTES)
        .bind::<BigInt, _>(limit)
        .load::<ClaimRow>(&mut conn)
        .map_err(|error| format!("could not claim due scheduled mail: {error}"))?;

        Ok(rows
            .into_iter()
            .map(|row| ScheduledJob {
                id: row.id,
                user_id: row.user_id,
                account_id: row.account_id,
                to: row.to_addresses,
                cc: row.cc_addresses,
                bcc: row.bcc_addresses,
                subject: row.subject,
                body: row.body,
                is_html: row.is_html,
                attachments_json: row.attachments_json.unwrap_or_else(|| "[]".to_string()),
                in_reply_to: row.in_reply_to,
                references: row.references_header,
                track_opens: row.track_opens,
                tracking_disclosure: row.tracking_disclosure,
                notify_opens: row.notify_opens,
                attempts: row.attempts,
            })
            .collect())
    }

    fn mark_sent(&self, id: Uuid, now: DateTime<Utc>) -> Result<(), String> {
        let mut conn = self
            .pool
            .get()
            .map_err(|error| format!("database pool unavailable: {error}"))?;
        diesel::sql_query(
            "UPDATE scheduled_emails SET status = 'sent', sent_at = $2, \
                 claimed_at = NULL, claimed_by = NULL, error_message = NULL \
             WHERE id = $1 AND status = 'pending'",
        )
        .bind::<DieselUuid, _>(id)
        .bind::<Timestamptz, _>(now)
        .execute(&mut conn)
        .map_err(|error| format!("could not mark scheduled mail {id} sent: {error}"))?;
        Ok(())
    }

    fn mark_failed(&self, id: Uuid, error: &str) -> Result<(), String> {
        let mut conn = self
            .pool
            .get()
            .map_err(|error| format!("database pool unavailable: {error}"))?;
        let reason: String = error.chars().take(1_000).collect();
        diesel::sql_query(
            "UPDATE scheduled_emails SET status = 'failed', error_message = $2, \
                 claimed_at = NULL, claimed_by = NULL \
             WHERE id = $1 AND status = 'pending'",
        )
        .bind::<DieselUuid, _>(id)
        .bind::<Text, _>(&reason)
        .execute(&mut conn)
        .map_err(|db_error| format!("could not record the failure of scheduled mail {id}: {db_error}"))?;
        Ok(())
    }

    fn cancel(&self, id: Uuid, user_id: Uuid) -> Result<bool, String> {
        let mut conn = self
            .pool
            .get()
            .map_err(|error| format!("database pool unavailable: {error}"))?;
        let cancelled = diesel::sql_query(
            "UPDATE scheduled_emails SET status = 'cancelled', \
                 claimed_at = NULL, claimed_by = NULL \
             WHERE id = $1 AND user_id = $2 AND status = 'pending' \
               AND claimed_at IS NULL \
             RETURNING id",
        )
        .bind::<DieselUuid, _>(id)
        .bind::<DieselUuid, _>(user_id)
        .get_result::<IdRow>(&mut conn);

        match cancelled {
            Ok(_) => Ok(true),
            Err(diesel::result::Error::NotFound) => Ok(false),
            Err(error) => Err(format!("could not cancel scheduled mail {id}: {error}")),
        }
    }
}
