//! Transactional creation/reservation of signup attempts (#4230, #4649).
//!
//! Public signup creates only the attempt row and its address reservation.
//! Organizations, branches, bots, contacts, subscriptions, invoices,
//! workspaces and seller bindings are allocated after email verification.

use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text as SqlText, Timestamptz, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use uuid::Uuid;

use super::cleanup::cleanup_provisional_resources_in_tx;
use super::model::{
    SetupStage, SignupStatus, VerificationState, SIGNUP_ATTEMPT_TTL_SECONDS,
};
use super::rules::effective_status;
use super::store::{
    expire_attempt_and_release, load_attempt_by_email_for_update, load_attempt_by_id,
    load_attempt_by_idempotency_for_update, AttemptRow,
};
use super::store_address::{reserve_address, routing_namespace_in_use};

pub(crate) struct CreateAttemptInput {
    pub idempotency_key: String,
    pub resume_token_hash: String,
    pub request_fingerprint: String,
    pub email: String,
    pub display_name: String,
    pub bot_name: String,
    pub bot_slug: String,
    pub bot_host: String,
    pub provider: Option<String>,
    pub offer: Option<String>,
    pub provider_slug: Option<String>,
    pub plan: String,
    pub template: Option<String>,
    pub locale: Option<String>,
    pub request_summary: serde_json::Value,
    pub support_reference: String,
}

pub(crate) enum CreateAttemptOutcome {
    Created(AttemptRow),
    Existing(AttemptRow),
    ReviewRequired,
    AddressUnavailable,
}

enum TxError {
    Db(String),
    AddressUnavailable,
}

pub(crate) fn create_or_resume_attempt(
    conn: &mut PgConnection,
    input: CreateAttemptInput,
    now: DateTime<Utc>,
) -> Result<CreateAttemptOutcome, String> {
    let idempotency_key = input.idempotency_key.clone();
    let email = input.email.clone();
    let fingerprint = input.request_fingerprint.clone();
    diesel::sql_query("BEGIN")
        .execute(conn)
        .map_err(|e| format!("BEGIN: {e}"))?;
    let tx_result = create_or_resume_inner(conn, input, now);
    match tx_result {
        Ok((outcome, commit)) => {
            let end = if commit { "COMMIT" } else { "ROLLBACK" };
            if let Err(e) = diesel::sql_query(end).execute(conn) {
                if commit {
                    let _ = diesel::sql_query("ROLLBACK").execute(conn);
                }
                return Err(format!("{end}: {e}"));
            }
            Ok(outcome)
        }
        Err(TxError::AddressUnavailable) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            Ok(CreateAttemptOutcome::AddressUnavailable)
        }
        Err(TxError::Db(message)) => {
            let _ = diesel::sql_query("ROLLBACK").execute(conn);
            if message.contains("duplicate key") || message.contains("unique constraint") {
                if let Some(existing) =
                    load_attempt_by_idempotency_for_update(conn, &idempotency_key)?
                {
                    return Ok(replay_outcome(existing, &fingerprint));
                }
                if let Some(existing) = load_attempt_by_email_for_update(conn, &email)? {
                    return Ok(replay_outcome(existing, &fingerprint));
                }
            }
            Err(message)
        }
    }
}

fn replay_outcome(existing: AttemptRow, fingerprint: &str) -> CreateAttemptOutcome {
    if existing.request_fingerprint == fingerprint {
        CreateAttemptOutcome::Existing(existing)
    } else {
        CreateAttemptOutcome::ReviewRequired
    }
}

fn reuse_or_expire(
    conn: &mut PgConnection,
    existing: AttemptRow,
    fingerprint: &str,
    now: DateTime<Utc>,
) -> Result<Option<CreateAttemptOutcome>, TxError> {
    let state = effective_status(
        existing.parsed_status(),
        existing.completed_at,
        existing.expires_at,
        now,
    );
    if state != SignupStatus::Expired {
        return Ok(Some(replay_outcome(existing, fingerprint)));
    }
    expire_attempt_and_release(conn, existing.id, now).map_err(TxError::Db)?;
    cleanup_provisional_resources_in_tx(conn, existing.id, "reuse_expired", now)
        .map_err(TxError::Db)?;
    Ok(None)
}

fn create_or_resume_inner(
    conn: &mut PgConnection,
    input: CreateAttemptInput,
    now: DateTime<Utc>,
) -> Result<(CreateAttemptOutcome, bool), TxError> {
    if let Some(existing) = load_attempt_by_idempotency_for_update(conn, &input.idempotency_key)
        .map_err(TxError::Db)?
    {
        if let Some(outcome) = reuse_or_expire(conn, existing, &input.request_fingerprint, now)? {
            return Ok((outcome, true));
        }
    }
    if let Some(existing) =
        load_attempt_by_email_for_update(conn, &input.email).map_err(TxError::Db)?
    {
        if let Some(outcome) = reuse_or_expire(conn, existing, &input.request_fingerprint, now)? {
            return Ok((outcome, true));
        }
    }
    if routing_namespace_in_use(conn, &input.bot_slug, &input.bot_host).map_err(TxError::Db)? {
        return Ok((CreateAttemptOutcome::AddressUnavailable, false));
    }

    let attempt_id = Uuid::new_v4();
    let expires_at = now + Duration::seconds(SIGNUP_ATTEMPT_TTL_SECONDS);
    diesel::sql_query(
        "INSERT INTO signup_attempts \
         (id, idempotency_key, resume_token_hash, request_fingerprint, email, display_name, \
          bot_name, bot_slug, bot_host, provider, offer, plan, template, locale, request_summary, \
          status, verification_state, setup_stage, support_reference, created_at, updated_at, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                 $16, $17, $18, $19, $20, $20, $21)",
    )
    .bind::<SqlUuid, _>(attempt_id)
    .bind::<SqlText, _>(&input.idempotency_key)
    .bind::<SqlText, _>(&input.resume_token_hash)
    .bind::<SqlText, _>(&input.request_fingerprint)
    .bind::<SqlText, _>(&input.email)
    .bind::<SqlText, _>(&input.display_name)
    .bind::<SqlText, _>(&input.bot_name)
    .bind::<SqlText, _>(&input.bot_slug)
    .bind::<SqlText, _>(&input.bot_host)
    .bind::<Nullable<SqlText>, _>(input.provider.as_deref())
    .bind::<Nullable<SqlText>, _>(input.offer.as_deref())
    .bind::<SqlText, _>(&input.plan)
    .bind::<Nullable<SqlText>, _>(input.template.as_deref())
    .bind::<Nullable<SqlText>, _>(input.locale.as_deref())
    .bind::<diesel::sql_types::Jsonb, _>(&input.request_summary)
    .bind::<SqlText, _>(SignupStatus::AwaitingVerification.as_str())
    .bind::<SqlText, _>(VerificationState::Unverified.as_str())
    .bind::<SqlText, _>(SetupStage::Account.as_str())
    .bind::<SqlText, _>(&input.support_reference)
    .bind::<Timestamptz, _>(now)
    .bind::<Timestamptz, _>(expires_at)
    .execute(conn)
    .map_err(|e| TxError::Db(format!("signup attempt insert: {e}")))?;

    let reserved = reserve_address(
        conn,
        attempt_id,
        &input.bot_host,
        &input.bot_slug,
        now,
        expires_at,
    )
    .map_err(TxError::Db)?;
    if reserved == 0 {
        return Err(TxError::AddressUnavailable);
    }

    let row = load_attempt_by_id(conn, attempt_id)
        .map_err(TxError::Db)?
        .ok_or_else(|| TxError::Db("signup attempt disappeared after insert".to_string()))?;
    Ok((CreateAttemptOutcome::Created(row), true))
}
