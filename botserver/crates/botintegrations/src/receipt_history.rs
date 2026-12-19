//! Receipt-trace history appended to connection events (#4390).
//!
//! Connection history keeps the existing integration audit events and adds
//! sanitized receipt-trace events linked to the same consented connection.

use diesel::RunQueryDsl;
use serde_json::Value;

use crate::scope::ConnectionScope;

pub fn append_receipt_trace_events(
    conn: &mut diesel::PgConnection,
    scope: &ConnectionScope,
    connection_id: uuid::Uuid,
    items: &mut Vec<Value>,
) {
    #[derive(diesel::QueryableByName)]
    struct TraceEventRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: uuid::Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        operation_id: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        event_type: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        actor: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        event_time: chrono::DateTime<chrono::Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        source: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        reason: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        receipt_id: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        payment_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        invoice_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        source_transaction_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        import_run_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        account_masked: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        reviewer_id: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        reviewer_decision: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Text)]
        amount: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        currency: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        before_amount: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        after_amount: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        erp_entry_id: Option<String>,
    }
    let rows: Vec<TraceEventRow> = match diesel::sql_query(
        "SELECT id, operation_id, event_type, actor, event_time, source, reason, \
                receipt_id::text AS receipt_id, payment_id::text AS payment_id, \
                invoice_id::text AS invoice_id, source_transaction_id::text AS source_transaction_id, \
                import_run_id, account_masked, reviewer_id, reviewer_decision, \
                amount::text AS amount, currency, before_amount::text AS before_amount, \
                after_amount::text AS after_amount, erp_entry_id::text AS erp_entry_id \
         FROM billing_receipt_traces \
         WHERE org_id = $1 AND branch_id = $2 AND bot_id = $3 AND consent_connection_id = $4 \
         ORDER BY event_time DESC, id DESC LIMIT 100",
    )
    .bind::<diesel::sql_types::Uuid, _>(scope.org_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.branch_id)
    .bind::<diesel::sql_types::Uuid, _>(scope.bot_id)
    .bind::<diesel::sql_types::Uuid, _>(connection_id)
    .load(conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("receipt trace history query failed: {error}");
            return;
        }
    };
    for row in rows {
        let projection_state = if row.erp_entry_id.is_some() {
            "already_posted"
        } else {
            "unposted_unmapped"
        };
        let metadata = crate::metadata::sanitize_metadata(&serde_json::json!({
            "receipt_id": row.receipt_id,
            "payment_id": row.payment_id,
            "invoice_id": row.invoice_id,
            "source_transaction_id": row.source_transaction_id,
            "import_run_id": row.import_run_id,
            "operation_id": row.operation_id,
            "actor": row.actor,
            "source": row.source,
            "reason": row.reason,
            "account_masked": row.account_masked,
            "reviewer_id": row.reviewer_id,
            "reviewer_decision": row.reviewer_decision,
            "amount": row.amount,
            "currency": row.currency,
            "before_amount": row.before_amount,
            "after_amount": row.after_amount,
            "erp_entry_id": row.erp_entry_id,
            "projection_state": projection_state,
        }));
        items.push(serde_json::json!({
            "id": row.id,
            "connection_id": connection_id,
            "event_type": row.event_type,
            "outcome": "ok",
            "risk_level": "low",
            "metadata": metadata,
            "created_at": row.event_time,
        }));
    }
}
