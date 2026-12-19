//! Durable, atomic bank-feed persistence (#4387).
//!
//! `banking_transactions` is the single authoritative read model for provider
//! feeds; `banking_feed_*` tables carry identity mapping, checkpoints, run
//! counters, quarantine and correction evidence. Existing manual/API rows and
//! the separate cash-flow sheet table are never rewritten or deleted here.

use std::collections::BTreeSet;

use botbanking::feed_core::{FeedError, StagedImport};
use botbanking::feed_model::{
    normalized_environment, FeedLedger, FeedStatus, FeedTransaction, SourceKey,
    StoredFeedTransaction,
};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::scope::ConnectionScope;

use super::banking_ingest_accounts::{local_account_for, persist_balances};
use super::banking_ingest_corrections::open_credit_correction_review;
use super::banking_ingest_transactions::{insert_quarantine, upsert_transaction};
use super::banking_ingest_util::{minor_from_decimal, table_exists};

fn feed_error(error: FeedError) -> IntegrationError {
    IntegrationError::Validation(error.to_string())
}

#[derive(diesel::QueryableByName)]
struct ProviderRow {
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount: rust_decimal::Decimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    description: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    booked_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    external_reference: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    branch_id: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    provider_slug: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    environment: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    connection_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    source_account_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    external_transaction_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    revision: i64,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    source_reference: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
    value_date: Option<chrono::NaiveDate>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    reversal_of: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    import_run_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    allocation_linked: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    has_allocation: bool,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    correction_review_required: bool,
}

pub fn load_ledger(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: &str,
    provider_slug: &str,
    environment: &str,
) -> Result<FeedLedger, IntegrationError> {
    let environment = normalized_environment(environment);
    let has_allocations = table_exists(conn, "public.billing_payment_allocations")?;
    let sql = if has_allocations {
        "SELECT amount, currency, description, status, booked_at, external_reference, \
                branch_id::text AS branch_id, provider_slug, environment, connection_id, \
                source_account_id, external_transaction_id, revision, source_reference, \
                value_date, reversal_of, import_run_id, allocation_linked, \
                EXISTS (SELECT 1 FROM billing_payment_allocations a \
                        WHERE a.branch_id = banking_transactions.branch_id \
                          AND a.source_type = 'bank_credit' \
                          AND a.source_transaction_id = banking_transactions.id::text) AS has_allocation, \
                correction_review_required \
         FROM banking_transactions \
         WHERE branch_id = $1 AND provenance = 'provider' AND provider_slug = $2 \
           AND environment = $3 ORDER BY created_at ASC, id ASC"
    } else {
        "SELECT amount, currency, description, status, booked_at, external_reference, \
                branch_id::text AS branch_id, provider_slug, environment, connection_id, \
                source_account_id, external_transaction_id, revision, source_reference, \
                value_date, reversal_of, import_run_id, allocation_linked, \
                FALSE AS has_allocation, correction_review_required \
         FROM banking_transactions \
         WHERE branch_id = $1 AND provenance = 'provider' AND provider_slug = $2 \
           AND environment = $3 ORDER BY created_at ASC, id ASC"
    };
    let rows: Vec<ProviderRow> = diesel::sql_query(sql)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Text, _>(provider_slug)
    .bind::<diesel::sql_types::Text, _>(&environment)
    .load(conn)?;
    let mut ledger = FeedLedger::new(connection_id);
    for row in rows {
        let Some(source_account_id) = row.source_account_id.clone() else {
            continue;
        };
        let Some(external_id) = row.external_transaction_id.clone() else {
            continue;
        };
        let Some(status) = FeedStatus::parse(&row.status) else {
            continue;
        };
        let provider = row
            .provider_slug
            .clone()
            .unwrap_or_else(|| provider_slug.to_string());
        let env = row
            .environment
            .clone()
            .unwrap_or_else(|| environment.clone());
        let transaction = FeedTransaction {
            branch_id: row.branch_id.clone(),
            provider_slug: provider,
            environment: env,
            connection_id: row
                .connection_id
                .map(|value| value.to_string())
                .unwrap_or_else(|| connection_id.to_string()),
            source_account_id,
            external_id: Some(external_id),
            revision: u64::try_from(row.revision.max(0)).unwrap_or(0),
            status,
            amount_minor: minor_from_decimal(row.amount),
            currency: row.currency.clone(),
            booking_date: row.booked_at.format("%Y-%m-%d").to_string(),
            value_date: row
                .value_date
                .map(|date| date.format("%Y-%m-%d").to_string()),
            source_reference: row
                .source_reference
                .clone()
                .or_else(|| row.external_reference.clone()),
            reversal_of: row.reversal_of.clone(),
            description_masked: if row.description.trim().is_empty() {
                None
            } else {
                Some(row.description.clone())
            },
        };
        let Some(key) = SourceKey::from_transaction(&transaction) else {
            continue;
        };
        let run = row
            .import_run_id
            .clone()
            .unwrap_or_else(|| "legacy".to_string());
        ledger.transactions.push(StoredFeedTransaction {
            key,
            transaction,
            first_import_run: run.clone(),
            last_import_run: run,
            allocation_linked: row.allocation_linked || row.has_allocation,
            correction_review_required: row.correction_review_required,
            history: Vec::new(),
        });
    }
    #[derive(diesel::QueryableByName)]
    struct RunIdRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        run_id: String,
    }
    let connection_uuid = Uuid::parse_str(connection_id).unwrap_or_else(|_| Uuid::nil());
    let runs: Vec<RunIdRow> = diesel::sql_query(
        "SELECT run_id FROM banking_feed_import_runs WHERE connection_id = $1 \
         AND status IN ('verified', 'partial') ORDER BY started_at ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(connection_uuid)
    .load(conn)?;
    ledger.committed_runs = runs.into_iter().map(|row| row.run_id).collect();
    #[derive(diesel::QueryableByName)]
    struct CursorRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        cursor: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        last_success_run: Option<String>,
    }
    let cursor: Option<CursorRow> = diesel::sql_query(
        "SELECT cursor, last_success_run FROM banking_feed_checkpoints \
         WHERE connection_id = $1 ORDER BY last_success_at DESC NULLS LAST LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(connection_uuid)
    .get_result(conn)
    .optional()?;
    if let Some(cursor) = cursor {
        ledger.checkpoint.cursor = cursor.cursor;
        ledger.checkpoint.last_success_run = cursor.last_success_run;
    }
    Ok(ledger)
}

pub fn persist_staged_import(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    provider_slug: &str,
    environment: &str,
    run_id: &str,
    staged: StagedImport,
    consent_active: bool,
) -> Result<Value, IntegrationError> {
    conn.transaction::<Value, IntegrationError, _>(|tx| {
        let before = load_ledger(tx, scope, &connection_id.to_string(), provider_slug, environment)?;
        let mut ledger = before.clone();
        let summary = staged.commit(&mut ledger, consent_active).map_err(feed_error)?;
        let environment = normalized_environment(environment);

        for stored in &ledger.transactions {
            let previous = before
                .transactions
                .iter()
                .find(|item| item.key == stored.key);
            let changed = previous
                .map(|item| {
                    item.transaction != stored.transaction
                        || item.correction_review_required != stored.correction_review_required
                        || item.allocation_linked != stored.allocation_linked
                })
                .unwrap_or(true);
            if !changed {
                continue;
            }
            let local_account = local_account_for(
                tx,
                scope,
                connection_id,
                &stored.key.provider_slug,
                &stored.key.environment,
                &stored.key.source_account_id,
                &stored.key.currency,
            )?;
            let transaction_id =
                upsert_transaction(tx, scope, connection_id, local_account, stored, previous)?;
            if stored.correction_review_required
                && previous
                    .map(|item| item.transaction != stored.transaction)
                    .unwrap_or(true)
            {
                open_credit_correction_review(tx, scope.branch_id, transaction_id, stored)?;
            }
        }

        for row in &ledger.quarantine {
            if !before.quarantine.contains(row) {
                insert_quarantine(tx, connection_id, scope.branch_id, row)?;
            }
        }

        if summary.is_verified() {
            let mut accounts: BTreeSet<String> = ledger
                .transactions
                .iter()
                .map(|stored| stored.key.source_account_id.clone())
                .collect();
            for account in ledger.balances.iter() {
                accounts.insert(account.source_account_id.clone());
            }
            for source_account in accounts {
                diesel::sql_query(
                    "INSERT INTO banking_feed_checkpoints \
                     (connection_id, branch_id, provider_slug, environment, source_account_id, \
                      cursor, last_success_run, last_success_at, updated_at) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), NOW()) \
                     ON CONFLICT (connection_id, source_account_id) DO UPDATE SET \
                      branch_id = EXCLUDED.branch_id, provider_slug = EXCLUDED.provider_slug, \
                      environment = EXCLUDED.environment, \
                      cursor = COALESCE(EXCLUDED.cursor, banking_feed_checkpoints.cursor), \
                      last_success_run = EXCLUDED.last_success_run, \
                      last_success_at = NOW(), updated_at = NOW()",
                )
                .bind::<diesel::sql_types::Uuid, _>(connection_id)
                .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
                .bind::<diesel::sql_types::Text, _>(provider_slug)
                .bind::<diesel::sql_types::Text, _>(&environment)
                .bind::<diesel::sql_types::Text, _>(&source_account)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
                    ledger.checkpoint.cursor.as_deref(),
                )
                .bind::<diesel::sql_types::Text, _>(run_id)
                .execute(tx)?;
            }
            persist_balances(tx, scope, connection_id, &environment, &ledger.balances)?;
        }

        let status = if summary.is_verified() { "verified" } else { "partial" };
        let error_reason = if summary.is_verified() {
            None
        } else {
            Some("quarantined_or_failed_rows")
        };
        diesel::sql_query(
            "INSERT INTO banking_feed_import_runs \
             (id, connection_id, org_id, branch_id, bot_id, owner_user_id, provider_slug, \
              environment, run_id, status, added, updated, skipped, failed, quarantined, \
              cursor_before, cursor_after, error_reason, started_at, finished_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, \
                     $16, $17, $18, NOW(), NOW()) \
             ON CONFLICT (connection_id, run_id) DO UPDATE SET \
              status = EXCLUDED.status, added = EXCLUDED.added, updated = EXCLUDED.updated, \
              skipped = EXCLUDED.skipped, failed = EXCLUDED.failed, \
              quarantined = EXCLUDED.quarantined, cursor_after = EXCLUDED.cursor_after, \
              error_reason = EXCLUDED.error_reason, finished_at = NOW()",
        )
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
        .bind::<diesel::sql_types::Uuid, _>(scope.owner_user_id())
        .bind::<diesel::sql_types::Text, _>(provider_slug)
        .bind::<diesel::sql_types::Text, _>(&environment)
        .bind::<diesel::sql_types::Text, _>(run_id)
        .bind::<diesel::sql_types::Text, _>(status)
        .bind::<diesel::sql_types::Integer, _>(summary.added as i32)
        .bind::<diesel::sql_types::Integer, _>(summary.updated as i32)
        .bind::<diesel::sql_types::Integer, _>(summary.skipped as i32)
        .bind::<diesel::sql_types::Integer, _>(summary.failed as i32)
        .bind::<diesel::sql_types::Integer, _>(summary.failed as i32)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
            before.checkpoint.cursor.as_deref(),
        )
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
            summary.committed_cursor.as_deref(),
        )
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(error_reason)
        .execute(tx)?;

        Ok(json!({
            "run_id": summary.run_id,
            "state": if summary.is_verified() { "verified" } else { "partial" },
            "verified": summary.is_verified(),
            "added": summary.added,
            "updated": summary.updated,
            "skipped": summary.skipped,
            "failed": summary.failed,
            "quarantined": summary.failed,
            "correction_reviews": summary.correction_reviews,
            "cursor_after": summary.committed_cursor,
        }))
    })
}
