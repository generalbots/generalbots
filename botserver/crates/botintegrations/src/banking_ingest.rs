//! Read model for the Banking connection detail and per-run counts (#4387).

use chrono::{DateTime, Utc};
use diesel::OptionalExtension;
use diesel::prelude::*;
use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::banking_core::{BankingConsent, ConsentStatus};
use crate::banking_feed::{import_run_state, ConsentState, ImportCounts};
use crate::error::IntegrationError;
use crate::scope::ConnectionScope;

#[derive(diesel::QueryableByName)]
struct RunRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    run_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    added: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    updated: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    skipped: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    failed: i32,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    quarantined: i32,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    cursor_before: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    cursor_after: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    error_reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    started_at: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    finished_at: Option<DateTime<Utc>>,
}

#[derive(diesel::QueryableByName)]
struct CheckpointRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    cursor: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    last_success_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    last_success_run: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    window_end: Option<DateTime<Utc>>,
}

#[derive(diesel::QueryableByName)]
struct AccountRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    masked_label: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    environment: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    provider_slug: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    external_account_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    available_balance: Option<Decimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    booked_balance: Option<Decimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
    balance_as_of: Option<DateTime<Utc>>,
}

pub fn consent_state_for(consent: Option<&BankingConsent>, now: i64) -> ConsentState {
    match consent {
        None => ConsentState::Unknown,
        Some(value) => match value.effective_status(now) {
            ConsentStatus::Active => ConsentState::Active,
            ConsentStatus::Pending => ConsentState::Pending,
            ConsentStatus::Expired => ConsentState::Expired,
            ConsentStatus::Revoked => ConsentState::Revoked,
        },
    }
}

fn load_run(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
) -> Result<Option<RunRow>, IntegrationError> {
    Ok(diesel::sql_query(
        "SELECT id, run_id, status, added, updated, skipped, failed, quarantined, \
                cursor_before, cursor_after, error_reason, started_at, finished_at \
         FROM banking_feed_import_runs \
         WHERE connection_id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 \
           AND owner_user_id = $4 \
         ORDER BY started_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .get_result(conn)
    .optional()?)
}

fn run_to_json(row: &RunRow, consent: ConsentState) -> Value {
    let counts = ImportCounts {
        added: u32::try_from(row.added.max(0)).unwrap_or(0),
        updated: u32::try_from(row.updated.max(0)).unwrap_or(0),
        skipped: u32::try_from(row.skipped.max(0)).unwrap_or(0),
        failed: u32::try_from(row.failed.max(0)).unwrap_or(0),
        quarantined: u32::try_from(row.quarantined.max(0)).unwrap_or(0),
    };
    let state = import_run_state(Some(&row.status), counts, consent);
    json!({
        "id": row.id,
        "run_id": row.run_id.clone(),
        "status": row.status.clone(),
        "state": state.as_str(),
        "added": counts.added,
        "updated": counts.updated,
        "skipped": counts.skipped,
        "failed": counts.failed,
        "quarantined": counts.quarantined,
        "cursor_before": row.cursor_before.clone(),
        "cursor_after": row.cursor_after.clone(),
        "error_reason": row.error_reason.clone(),
        "started_at": row.started_at.clone(),
        "finished_at": row.finished_at.clone(),
        "last_attempt": row.finished_at.clone().unwrap_or(row.started_at.clone()),
    })
}

pub fn load_import_view(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    consent: Option<&BankingConsent>,
    now: i64,
) -> Result<Value, IntegrationError> {
    let consent_state = consent_state_for(consent, now);
    let latest = load_run(conn, scope, connection_id)?;
    let checkpoint: Option<CheckpointRow> = diesel::sql_query(
        "SELECT cursor, last_success_at, last_success_run, window_end \
         FROM banking_feed_checkpoints \
         WHERE connection_id = $1 AND branch_id = $2 \
         ORDER BY (last_success_at IS NULL), last_success_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .get_result(conn)
    .optional()?;
    let accounts: Vec<AccountRow> = diesel::sql_query(
        "SELECT masked_label, environment, provider_slug, external_account_id, currency, \
                available_balance, booked_balance, balance_as_of \
         FROM banking_feed_accounts \
         WHERE connection_id = $1 AND org_id = $2 AND branch_id = $3 \
         ORDER BY masked_label ASC LIMIT 50",
    )
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .load(conn)?;

    let masked_accounts: Vec<Value> = accounts
        .iter()
        .map(|account| {
            json!({
                "masked_account": account.masked_label.clone(),
                "environment": account.environment.clone(),
                "provider": account.provider_slug.clone(),
                "source_account_id": account.external_account_id.clone(),
                "currency": account.currency.clone(),
                "available_balance": account.available_balance.as_ref().map(|value| value.to_string()),
                "booked_balance": account.booked_balance.as_ref().map(|value| value.to_string()),
                "balance_as_of": account.balance_as_of.clone(),
            })
        })
        .collect();
    let fallback_masked: Vec<Value> = consent
        .map(|value| {
            value
                .allowed_accounts
                .iter()
                .map(|account| {
                    json!({
                        "masked_account": crate::banking_core::mask_account(account),
                        "currency": null,
                        "available_balance": null,
                        "booked_balance": null,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let run_value = latest.as_ref().map(|row| run_to_json(row, consent_state));
    let last_success = checkpoint
        .as_ref()
        .and_then(|row| row.last_success_at.clone())
        .or_else(|| {
            latest
                .as_ref()
                .filter(|row| {
                    import_run_state(
                        Some(&row.status),
                        ImportCounts {
                            added: u32::try_from(row.added.max(0)).unwrap_or(0),
                            updated: u32::try_from(row.updated.max(0)).unwrap_or(0),
                            skipped: u32::try_from(row.skipped.max(0)).unwrap_or(0),
                            failed: u32::try_from(row.failed.max(0)).unwrap_or(0),
                            quarantined: u32::try_from(row.quarantined.max(0)).unwrap_or(0),
                        },
                        consent_state,
                    ) == crate::banking_feed::ImportRunState::Verified
                })
                .and_then(|row| {
                    row.finished_at
                        .clone()
                        .or_else(|| Some(row.started_at.clone()))
                })
        });
    let state = run_value
        .as_ref()
        .and_then(|value| value.get("state"))
        .cloned()
        .unwrap_or_else(|| json!("unknown"));
    Ok(json!({
        "state": state,
        "last_attempt": latest.as_ref().map(|row| row.finished_at.clone().unwrap_or_else(|| row.started_at.clone())),
        "last_success": last_success,
        "masked_accounts": if masked_accounts.is_empty() { fallback_masked } else { masked_accounts },
        "run": run_value,
        "checkpoint": checkpoint.as_ref().map(|row| json!({
            "cursor": row.cursor.clone(),
            "window_end": row.window_end.clone(),
            "last_success_at": row.last_success_at.clone(),
            "last_success_run": row.last_success_run.clone(),
        })),
        "consent_state": consent_state.as_str(),
    }))
}

pub fn list_runs(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    consent: Option<&BankingConsent>,
    now: i64,
) -> Result<Vec<Value>, IntegrationError> {
    #[derive(diesel::QueryableByName)]
    struct Rows {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        run_id: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        added: i32,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        updated: i32,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        skipped: i32,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        failed: i32,
        #[diesel(sql_type = diesel::sql_types::Integer)]
        quarantined: i32,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        cursor_before: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        cursor_after: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        error_reason: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        started_at: DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
        finished_at: Option<DateTime<Utc>>,
    }
    let consent_state = consent_state_for(consent, now);
    let rows: Vec<Rows> = diesel::sql_query(
        "SELECT id, run_id, status, added, updated, skipped, failed, quarantined, \
                cursor_before, cursor_after, error_reason, started_at, finished_at \
         FROM banking_feed_import_runs \
         WHERE connection_id = $5 AND org_id = $1 AND branch_id = $2 AND bot_id = $3 \
           AND owner_user_id = $4 \
         ORDER BY started_at DESC LIMIT 50",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .load(conn)?;
    Ok(rows
        .iter()
        .map(|row| {
            let run = RunRow {
                id: row.id,
                run_id: row.run_id.clone(),
                status: row.status.clone(),
                added: row.added,
                updated: row.updated,
                skipped: row.skipped,
                failed: row.failed,
                quarantined: row.quarantined,
                cursor_before: row.cursor_before.clone(),
                cursor_after: row.cursor_after.clone(),
                error_reason: row.error_reason.clone(),
                started_at: row.started_at,
                finished_at: row.finished_at,
            };
            run_to_json(&run, consent_state)
        })
        .collect())
}

pub fn record_run_failure(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    provider_slug: &str,
    environment: &str,
    run_id: &str,
    reason: &str,
) -> Result<(), IntegrationError> {
    diesel::sql_query(
        "INSERT INTO banking_feed_import_runs \
         (id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
          environment, run_id, status, error_reason, started_at, finished_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'failed', $10, NOW(), NOW()) \
         ON CONFLICT (connection_id, run_id) DO UPDATE SET \
          status = 'failed', error_reason = EXCLUDED.error_reason, \
          finished_at = NOW()",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
    .bind::<diesel::sql_types::Text, _>(provider_slug)
    .bind::<diesel::sql_types::Text, _>(environment)
    .bind::<diesel::sql_types::Text, _>(run_id)
    .bind::<diesel::sql_types::Text, _>(reason)
    .execute(conn)?;
    Ok(())
}
