//! Provider transaction upsert, revision history and quarantine (#4387).

use botbanking::feed_model::{QuarantinedRow, StoredFeedTransaction};
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::scope::ConnectionScope;

use super::banking_ingest_util::{decimal_from_minor, parse_date};

pub fn upsert_transaction(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    local_account: Uuid,
    stored: &StoredFeedTransaction,
    previous: Option<&StoredFeedTransaction>,
) -> Result<Uuid, IntegrationError> {
    let transaction = &stored.transaction;
    let key = &stored.key;
    let amount = decimal_from_minor(transaction.amount_minor);
    let kind = if transaction.amount_minor >= 0 {
        "credit"
    } else {
        "debit"
    };
    let value_date = transaction.value_date.as_deref().and_then(parse_date);
    let revision = i64::try_from(transaction.revision).unwrap_or(i64::MAX);
    let description = transaction
        .description_masked
        .as_deref()
        .unwrap_or("Imported bank transaction");
    let existing_id: Option<Uuid> = if previous.is_some() {
        #[derive(diesel::QueryableByName)]
        struct IdRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        diesel::sql_query(
            "SELECT id FROM banking_transactions \
             WHERE branch_id = $1 AND provenance = 'provider' AND provider_slug = $2 \
               AND environment = $3 AND source_account_id = $4 AND currency = $5 \
               AND external_transaction_id = $6 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
        .bind::<diesel::sql_types::Text, _>(&key.provider_slug)
        .bind::<diesel::sql_types::Text, _>(&key.environment)
        .bind::<diesel::sql_types::Text, _>(&key.source_account_id)
        .bind::<diesel::sql_types::Text, _>(&key.currency)
        .bind::<diesel::sql_types::Text, _>(&key.external_transaction_id)
        .get_result::<IdRow>(conn)
        .optional()?
        .map(|row| row.id)
    } else {
        None
    };
    let id = match existing_id {
        Some(id) => {
            diesel::sql_query(
                "UPDATE banking_transactions SET \
                 account_id = $2, kind = $3, amount = $4, currency = $5, description = $6, \
                 status = $7, external_reference = $8, \
                 booked_at = CASE WHEN CAST($9 AS TEXT) ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' \
                                  THEN CAST($9 AS TEXT)::date::timestamptz ELSE booked_at END, \
                 provider_slug = $10, environment = $11, connection_id = $12, \
                 source_account_id = $13, external_transaction_id = $14, revision = $15, \
                 source_reference = $16, value_date = $17, reversal_of = $18, \
                 import_run_id = $19, allocation_linked = $20, correction_review_required = $21 \
                 WHERE id = $1",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(local_account)
            .bind::<diesel::sql_types::Text, _>(kind)
            .bind::<diesel::sql_types::Numeric, _>(amount)
            .bind::<diesel::sql_types::Text, _>(&key.currency)
            .bind::<diesel::sql_types::Text, _>(description)
            .bind::<diesel::sql_types::Text, _>(transaction.status.as_str())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(transaction.source_reference.as_deref())
            .bind::<diesel::sql_types::Text, _>(&transaction.booking_date)
            .bind::<diesel::sql_types::Text, _>(&key.provider_slug)
            .bind::<diesel::sql_types::Text, _>(&key.environment)
            .bind::<diesel::sql_types::Uuid, _>(connection_id)
            .bind::<diesel::sql_types::Text, _>(&key.source_account_id)
            .bind::<diesel::sql_types::Text, _>(&key.external_transaction_id)
            .bind::<diesel::sql_types::BigInt, _>(revision)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(transaction.source_reference.as_deref())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(value_date)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(transaction.reversal_of.as_deref())
            .bind::<diesel::sql_types::Text, _>(&stored.last_import_run)
            .bind::<diesel::sql_types::Bool, _>(stored.allocation_linked)
            .bind::<diesel::sql_types::Bool, _>(stored.correction_review_required)
            .execute(conn)?;
            if let Some(previous) = previous {
                if previous.transaction != *transaction {
                    insert_history(conn, id, scope.branch_id, previous)?;
                }
            }
            id
        }
        None => {
            let id = Uuid::new_v4();
            diesel::sql_query(
                "INSERT INTO banking_transactions \
                 (id, account_id, kind, amount, currency, description, status, created_at, \
                  branch_id, side, external_reference, booked_at, provenance, provider_slug, \
                  environment, connection_id, source_account_id, external_transaction_id, \
                  revision, source_reference, value_date, reversal_of, import_run_id, \
                  allocation_linked, correction_review_required) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, NOW(), $8, 'bank', $9, \
                  CASE WHEN CAST($10 AS TEXT) ~ '^[0-9]{4}-[0-9]{2}-[0-9]{2}' \
                       THEN CAST($10 AS TEXT)::date::timestamptz ELSE NOW() END, \
                  'provider', $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $22)",
            )
            .bind::<diesel::sql_types::Uuid, _>(id)
            .bind::<diesel::sql_types::Uuid, _>(local_account)
            .bind::<diesel::sql_types::Text, _>(kind)
            .bind::<diesel::sql_types::Numeric, _>(amount)
            .bind::<diesel::sql_types::Text, _>(&key.currency)
            .bind::<diesel::sql_types::Text, _>(description)
            .bind::<diesel::sql_types::Text, _>(transaction.status.as_str())
            .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(transaction.source_reference.as_deref())
            .bind::<diesel::sql_types::Text, _>(&transaction.booking_date)
            .bind::<diesel::sql_types::Text, _>(&key.provider_slug)
            .bind::<diesel::sql_types::Text, _>(&key.environment)
            .bind::<diesel::sql_types::Uuid, _>(connection_id)
            .bind::<diesel::sql_types::Text, _>(&key.source_account_id)
            .bind::<diesel::sql_types::Text, _>(&key.external_transaction_id)
            .bind::<diesel::sql_types::BigInt, _>(revision)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(transaction.source_reference.as_deref())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(value_date)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(transaction.reversal_of.as_deref())
            .bind::<diesel::sql_types::Text, _>(&stored.last_import_run)
            .bind::<diesel::sql_types::Bool, _>(stored.allocation_linked)
            .bind::<diesel::sql_types::Bool, _>(stored.correction_review_required)
            .execute(conn)?;
            id
        }
    };
    Ok(id)
}

fn insert_history(
    conn: &mut diesel::PgConnection,
    transaction_id: Uuid,
    branch_id: Uuid,
    previous: &StoredFeedTransaction,
) -> Result<(), IntegrationError> {
    let amount = decimal_from_minor(previous.transaction.amount_minor);
    let revision = i64::try_from(previous.transaction.revision).unwrap_or(i64::MAX);
    diesel::sql_query(
        "INSERT INTO banking_feed_transaction_history \
         (id, banking_transaction_id, branch_id, provider_slug, environment, \
          source_account_id, external_transaction_id, import_run_id, revision, status, \
          amount, currency, booking_date, source_reference, reversal_of) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(transaction_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(&previous.key.provider_slug)
    .bind::<diesel::sql_types::Text, _>(&previous.key.environment)
    .bind::<diesel::sql_types::Text, _>(&previous.key.source_account_id)
    .bind::<diesel::sql_types::Text, _>(&previous.key.external_transaction_id)
    .bind::<diesel::sql_types::Text, _>(&previous.last_import_run)
    .bind::<diesel::sql_types::BigInt, _>(revision)
    .bind::<diesel::sql_types::Text, _>(previous.transaction.status.as_str())
    .bind::<diesel::sql_types::Numeric, _>(amount)
    .bind::<diesel::sql_types::Text, _>(&previous.key.currency)
    .bind::<diesel::sql_types::Text, _>(&previous.transaction.booking_date)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(previous.transaction.source_reference.as_deref())
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(previous.transaction.reversal_of.as_deref())
    .execute(conn)?;
    Ok(())
}

pub fn insert_quarantine(
    conn: &mut diesel::PgConnection,
    connection_id: Uuid,
    branch_id: Uuid,
    row: &QuarantinedRow,
) -> Result<(), IntegrationError> {
    diesel::sql_query(
        "INSERT INTO banking_feed_quarantine \
         (id, connection_id, branch_id, provider_slug, environment, source_account_id, \
          import_run_id, reason, amount, currency, booking_date) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(&row.provider_slug)
    .bind::<diesel::sql_types::Text, _>(&row.environment)
    .bind::<diesel::sql_types::Text, _>(&row.source_account_id)
    .bind::<diesel::sql_types::Text, _>(&row.import_run_id)
    .bind::<diesel::sql_types::Text, _>(&row.reason)
    .bind::<diesel::sql_types::Numeric, _>(decimal_from_minor(row.amount_minor))
    .bind::<diesel::sql_types::Text, _>(&row.currency)
    .bind::<diesel::sql_types::Text, _>(&row.booking_date)
    .execute(conn)?;
    Ok(())
}
