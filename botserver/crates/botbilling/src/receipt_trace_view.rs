//! Billing receipt-trace reads exposed for payment detail and credit review.

use bigdecimal::BigDecimal;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

use crate::receipt_trace::ensure_schema;

#[derive(Debug, QueryableByName)]
pub struct ReceiptTraceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub operation_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub event_type: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub actor: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    pub event_time: DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub source: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    pub receipt_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub payment_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub source_transaction_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub import_run_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub consent_connection_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub account_masked: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reviewer_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    pub reviewer_decision: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    pub currency: String,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    pub amount: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    pub before_amount: Option<BigDecimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Numeric>)]
    pub after_amount: Option<BigDecimal>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
    pub booking_date: Option<NaiveDate>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
    pub payment_date: Option<NaiveDate>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)]
    pub invoice_date: Option<NaiveDate>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub reversal_of_payment_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    pub erp_entry_id: Option<Uuid>,
}

/// Loads the append-only trace for one payment inside the verified branch.
pub fn load_trace_for_payment(
    conn: &mut PgConnection,
    branch_id: Uuid,
    payment_id: Uuid,
) -> Result<Vec<ReceiptTraceRow>, diesel::result::Error> {
    ensure_schema(conn)?;
    let sql = "SELECT id, operation_id, event_type, actor, event_time, source, reason, receipt_id, \
               payment_id, invoice_id, source_transaction_id, import_run_id, consent_connection_id, \
               account_masked, reviewer_id, reviewer_decision, currency, amount, before_amount, \
               after_amount, booking_date, payment_date, invoice_date, reversal_of_payment_id, \
               erp_entry_id \
               FROM billing_receipt_traces \
               WHERE branch_id = $1 AND (payment_id = $2 OR reversal_of_payment_id = $2) \
               ORDER BY event_time ASC, id ASC LIMIT 200";
    diesel::sql_query(sql)
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .bind::<diesel::sql_types::Uuid, _>(payment_id)
        .load::<ReceiptTraceRow>(conn)
}

/// Returns the latest explicit ERP projection state for a payment. There is no
/// supported automatic posting path for imported receipts in this slice, so
/// a trace without an ERP entry stays explicitly unposted.
pub fn projection_state_for_payment(
    conn: &mut PgConnection,
    branch_id: Uuid,
    payment_id: Uuid,
) -> Result<String, diesel::result::Error> {
    ensure_schema(conn)?;
    #[derive(QueryableByName)]
    struct ProjectionRow {
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
        erp_entry_id: Option<Uuid>,
    }
    let row: Option<ProjectionRow> = diesel::sql_query(
        "SELECT erp_entry_id FROM billing_receipt_traces \
         WHERE branch_id = $1 AND payment_id = $2 \
         ORDER BY event_time DESC, id DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Uuid, _>(payment_id)
    .get_result(conn)
    .optional()?;
    Ok(match row {
        Some(ProjectionRow {
            erp_entry_id: Some(_),
        }) => "already_posted",
        _ => "unposted_unmapped",
    }
    .to_string())
}
