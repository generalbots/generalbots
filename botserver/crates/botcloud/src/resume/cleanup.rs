//! Provisional signup resource cleanup for #4649.
//!
//! Only unverified expired, cancelled or failed attempts that still own durable
//! rows from the legacy eager-allocation flow are cleaned. Verified accounts,
//! ready setups, quote requests and template-choice attempts are never touched.

use chrono::{DateTime, Utc};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text as SqlText, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

use super::cleanup_sql::delete_provisional_rows;
use super::model::{SignupStatus, VerificationState};
use super::rules::effective_status;
use super::store::{
    load_attempt_by_id, load_attempt_by_id_for_update, release_reservation, save_attempt,
    AttemptRow,
};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SweepSummary {
    pub attempted: usize,
    pub cleaned: usize,
    pub failed: usize,
}

fn cleanup_is_eligible(attempt: &AttemptRow, now: DateTime<Utc>) -> bool {
    if attempt.parsed_verification() == VerificationState::Verified {
        return false;
    }
    let state = effective_status(
        attempt.parsed_status(),
        attempt.completed_at,
        attempt.expires_at,
        now,
    );
    matches!(
        state,
        SignupStatus::Expired | SignupStatus::Cancelled | SignupStatus::Failed
    )
}

fn has_provisional_resources(attempt: &AttemptRow) -> bool {
    attempt.org_id.is_some()
        || attempt.branch_id.is_some()
        || attempt.bot_id.is_some()
        || attempt.contact_id.is_some()
        || attempt.subscription_id.is_some()
        || attempt.invoice_id.is_some()
        || attempt.workspace_id.is_some()
        || attempt.customer_account_id.is_some()
        || attempt.provider_id.is_some()
}

fn record_cleanup_failure(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    error: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    let safe_error: String = error.chars().take(500).collect();
    diesel::sql_query(
        "UPDATE signup_attempts SET cleanup_state = 'failed', cleanup_attempted_at = $2, \
         cleanup_error = $3, updated_at = $2 WHERE id = $1",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<Timestamptz, _>(now)
    .bind::<SqlText, _>(&safe_error)
    .execute(conn)
    .map_err(|e| format!("signup cleanup failure record: {e}"))?;
    Ok(())
}

fn cleanup_inner(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<bool, String> {
    let Some(attempt) = load_attempt_by_id_for_update(conn, attempt_id)? else {
        return Ok(false);
    };
    if !cleanup_is_eligible(&attempt, now) {
        return Ok(false);
    }
    if !has_provisional_resources(&attempt) {
        diesel::sql_query(
            "UPDATE signup_attempts SET cleanup_state = 'cleaned', cleanup_attempted_at = $2, \
             cleanup_error = NULL, updated_at = $2 WHERE id = $1",
        )
        .bind::<SqlUuid, _>(attempt_id)
        .bind::<Timestamptz, _>(now)
        .execute(conn)
        .map_err(|e| format!("signup cleanup finalize: {e}"))?;
        release_reservation(conn, attempt_id, now)?;
        return Ok(true);
    }
    diesel::sql_query(
        "UPDATE signup_attempts SET cleanup_state = 'pending', cleanup_attempted_at = $2, \
         cleanup_error = NULL, updated_at = $2 WHERE id = $1",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|e| format!("signup cleanup start: {e}"))?;
    delete_provisional_rows(conn, &attempt, reason, now)?;
    release_reservation(conn, attempt_id, now)?;
    Ok(true)
}

/// Runs cleanup inside the caller's transaction using a savepoint so a failed
/// delete rolls back only the cleanup work.
pub(crate) fn cleanup_provisional_resources_in_tx(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query("SAVEPOINT signup_cleanup")
        .execute(conn)
        .map_err(|e| format!("signup cleanup savepoint: {e}"))?;
    match cleanup_inner(conn, attempt_id, reason, now) {
        Ok(_) => {
            diesel::sql_query("RELEASE SAVEPOINT signup_cleanup")
                .execute(conn)
                .map_err(|e| format!("signup cleanup release: {e}"))?;
            Ok(())
        }
        Err(error) => {
            let _ = diesel::sql_query("ROLLBACK TO SAVEPOINT signup_cleanup").execute(conn);
            let _ = diesel::sql_query("RELEASE SAVEPOINT signup_cleanup").execute(conn);
            Err(error)
        }
    }
}

/// Runs cleanup in its own transaction. On failure the transaction rolls back
/// and the attempt is marked `failed` for the periodic sweep to retry.
pub(crate) fn cleanup_provisional_resources_standalone(
    conn: &mut PgConnection,
    attempt_id: Uuid,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map_err(|e| format!("signup cleanup BEGIN: {e}"))?;
    match cleanup_inner(conn, attempt_id, reason, now) {
        Ok(_) => {
            if let Err(error) = diesel::sql_query("COMMIT").execute(conn) {
                let _ = diesel::sql_query("ROLLBACK").execute(conn);
                return Err(format!("signup cleanup COMMIT: {error}"));
            }
            Ok(())
        }
        Err(error) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            let _ = record_cleanup_failure(conn, attempt_id, &error, now);
            Err(error)
        }
    }
}

/// Marks an attempt expired, releases its address and best-effort cleans
/// provisional rows for unverified attempts.
pub(crate) fn expire_attempt_cleanup_aware(
    conn: &mut PgConnection,
    attempt: &mut AttemptRow,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if attempt.parsed_status() != SignupStatus::Expired {
        attempt.status = SignupStatus::Expired.as_str().to_string();
        attempt.updated_at = now;
        save_attempt(conn, attempt)?;
    }
    release_reservation(conn, attempt.id, now)?;
    if attempt.parsed_verification() != VerificationState::Verified {
        if let Err(error) =
            cleanup_provisional_resources_standalone(conn, attempt.id, reason, now)
        {
            tracing::warn!(
                "signup provisional cleanup failed for attempt {}: {error}",
                attempt.id
            );
        }
        if let Some(reloaded) = load_attempt_by_id(conn, attempt.id)? {
            *attempt = reloaded;
        }
    }
    Ok(())
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

/// Bounded sweep for abandoned or legacy unverified attempts that still own
/// provisional resources. Intended for the periodic background task.
pub fn sweep_provisional_cleanup(
    conn: &mut PgConnection,
    now: DateTime<Utc>,
    limit: i64,
) -> Result<SweepSummary, String> {
    let limit = limit.clamp(1, 500);
    let rows: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM signup_attempts \
         WHERE verification_state <> 'verified' \
           AND status IN ('awaiting_verification', 'failed', 'cancelled', 'expired') \
           AND cleanup_state IN ('none', 'failed') \
           AND (status IN ('failed', 'cancelled', 'expired') OR expires_at <= $1) \
           AND (org_id IS NOT NULL OR branch_id IS NOT NULL OR bot_id IS NOT NULL \
                OR contact_id IS NOT NULL OR subscription_id IS NOT NULL \
                OR invoice_id IS NOT NULL OR workspace_id IS NOT NULL \
                OR customer_account_id IS NOT NULL OR provider_id IS NOT NULL) \
           AND (cleanup_attempted_at IS NULL \
                OR cleanup_attempted_at <= $1 - interval '5 minutes') \
         ORDER BY expires_at ASC LIMIT $2",
    )
    .bind::<Timestamptz, _>(now)
    .bind::<BigInt, _>(limit)
    .get_results::<IdRow>(conn)
    .map_err(|e| format!("signup cleanup sweep query: {e}"))?;
    let attempted = rows.len();
    let mut cleaned = 0usize;
    let mut failed = 0usize;
    for row in rows {
        match cleanup_provisional_resources_standalone(conn, row.id, "sweep", now) {
            Ok(()) => cleaned += 1,
            Err(error) => {
                failed += 1;
                tracing::warn!("signup cleanup sweep attempt {} failed: {error}", row.id);
            }
        }
    }
    Ok(SweepSummary {
        attempted,
        cleaned,
        failed,
    })
}
