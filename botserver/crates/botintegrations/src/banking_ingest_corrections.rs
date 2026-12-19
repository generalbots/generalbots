//! Billing correction linkage for confirmed bank credits (#4387).
//!
//! Never rewrites or deletes a confirmed payment, allocation or invoice: a
//! provider correction opens one linked, reviewable discrepancy instead.

use botbanking::feed_model::{FeedStatus, StoredFeedTransaction};
use diesel::prelude::*;
use uuid::Uuid;

use crate::error::IntegrationError;

use super::banking_ingest_util::{decimal_from_minor, table_exists};

pub fn open_credit_correction_review(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    transaction_id: Uuid,
    stored: &StoredFeedTransaction,
) -> Result<(), IntegrationError> {
    if !table_exists(conn, "public.billing_payment_allocations")?
        || !table_exists(conn, "public.billing_credit_discrepancies")?
    {
        return Ok(());
    }
    let source_id = transaction_id.to_string();
    diesel::sql_query(
        "UPDATE banking_transactions SET allocation_linked = TRUE \
         WHERE id = $1 AND branch_id = $2 AND EXISTS (\
           SELECT 1 FROM billing_payment_allocations a \
           WHERE a.branch_id = $2 AND a.source_type = 'bank_credit' \
             AND a.source_transaction_id = $3)",
    )
    .bind::<diesel::sql_types::Uuid, _>(transaction_id)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(&source_id)
    .execute(conn)?;
    let status = stored.transaction.status.as_str();
    let reason = if stored.transaction.status == FeedStatus::Posted {
        "source_amount_changed".to_string()
    } else {
        format!("source_{status}")
    };
    let amount = decimal_from_minor(stored.transaction.amount_minor);
    diesel::sql_query(
        "INSERT INTO billing_credit_discrepancies \
         (id, branch_id, allocation_id, credit_id, invoice_id, reason, original_amount, \
          corrected_amount, corrected_status, raised_at, resolved) \
         SELECT $1, a.branch_id, a.id, $2, a.invoice_id, $3, a.amount, $4, $5, NOW(), FALSE \
         FROM billing_payment_allocations a \
         WHERE a.branch_id = $6 AND a.source_type = 'bank_credit' \
           AND a.source_transaction_id = $7 \
         ON CONFLICT (branch_id, allocation_id) WHERE resolved = FALSE DO NOTHING",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(transaction_id)
    .bind::<diesel::sql_types::Text, _>(&reason)
    .bind::<diesel::sql_types::Numeric, _>(amount)
    .bind::<diesel::sql_types::Text, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(&source_id)
    .execute(conn)?;
    Ok(())
}
