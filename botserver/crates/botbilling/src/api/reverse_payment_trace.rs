//! #4390 reversal trace wrapper around the atomic payment reversal.

use super::*;
use diesel::OptionalExtension;

#[derive(diesel::QueryableByName)]
struct ReversalTraceRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    payment_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    allocation_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    actor: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: chrono::DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct PaymentScopeRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    bot_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct InvoiceDueRow {
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount_due: bigdecimal::BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Date)]
    issue_date: chrono::NaiveDate,
}

#[derive(diesel::QueryableByName)]
struct TraceLinkRow {
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    source_transaction_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    consent_connection_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    import_run_id: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    account_masked: Option<String>,
}

pub async fn reverse_payment_with_trace(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ReversePaymentRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|error| {
        tracing::error!("billing payment reversal pool error: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "The payment could not be processed".to_string(),
        )
    })?;
    let context = crate::payment_posting::resolve_posting_context(
        &headers,
        &mut conn,
        &state.pool,
        &state.get_default_bot,
    )
    .map_err(|error| error.into_http())?;
    let outcome = conn
        .transaction::<serde_json::Value, crate::payment_posting::PostingError, _>(|tx| {
            let outcome = crate::payment_posting::reverse_payment(tx, &context, id, &req)?;
            let reversal_id = outcome
                .get("reversal_id")
                .and_then(|value| value.as_str())
                .and_then(|raw| Uuid::parse_str(raw).ok())
                .ok_or_else(|| {
                    crate::payment_posting::PostingError::api(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "reversal result is missing its identifier",
                    )
                })?;
            let reversal: ReversalTraceRow = diesel::sql_query(
                "SELECT payment_id, allocation_id, invoice_id, amount, currency, reason, actor, created_at \
                 FROM billing_payment_reversals WHERE id = $1 AND branch_id = $2",
            )
            .bind::<diesel::sql_types::Uuid, _>(reversal_id)
            .bind::<diesel::sql_types::Uuid, _>(context.branch_id)
            .get_result(tx)?;
            let payment: PaymentScopeRow = diesel::sql_query(
                "SELECT org_id, bot_id FROM billing_payments WHERE id = $1 AND branch_id = $2",
            )
            .bind::<diesel::sql_types::Uuid, _>(reversal.payment_id)
            .bind::<diesel::sql_types::Uuid, _>(context.branch_id)
            .get_result(tx)?;
            let invoice_due: Option<InvoiceDueRow> = match reversal.invoice_id {
                Some(invoice_id) => diesel::sql_query(
                    "SELECT amount_due, issue_date FROM billing_invoices WHERE id = $1 AND branch_id = $2",
                )
                .bind::<diesel::sql_types::Uuid, _>(invoice_id)
                .bind::<diesel::sql_types::Uuid, _>(context.branch_id)
                .get_result(tx)
                .optional()?,
                None => None,
            };
            let (before_amount, after_amount, invoice_date) = match invoice_due {
                Some(due) => {
                    let before = due.amount_due.clone() + reversal.amount.clone();
                    (Some(before), Some(due.amount_due), Some(due.issue_date))
                }
                None => (None, None, None),
            };
            crate::receipt_trace::ensure_schema(tx)?;
            let prior: Option<TraceLinkRow> = diesel::sql_query(
                "SELECT source_transaction_id, consent_connection_id, import_run_id, account_masked \
                 FROM billing_receipt_traces \
                 WHERE branch_id = $1 AND payment_id = $2 \
                 ORDER BY event_time DESC, id DESC LIMIT 1",
            )
            .bind::<diesel::sql_types::Uuid, _>(context.branch_id)
            .bind::<diesel::sql_types::Uuid, _>(reversal.payment_id)
            .get_result(tx)
            .optional()?;
            let trace_metadata = serde_json::json!({
                "payment_id": reversal.payment_id,
                "allocation_id": reversal.allocation_id,
                "invoice_id": reversal.invoice_id,
            });
            let operation_id = format!("payment-reversal:{reversal_id}");
            let actor = reversal
                .actor
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .unwrap_or(context.actor.as_str());
            crate::receipt_trace::append_trace(
                tx,
                &crate::receipt_trace::ReceiptTraceInput {
                    id: Uuid::new_v4(),
                    org_id: payment.org_id,
                    branch_id: context.branch_id,
                    bot_id: Some(payment.bot_id),
                    operation_id: &operation_id,
                    event_type: "receipt.reversed",
                    actor,
                    source: "payment_reversal",
                    reason: reversal.reason.as_deref(),
                    receipt_id: reversal_id,
                    payment_id: Some(reversal.payment_id),
                    invoice_id: reversal.invoice_id,
                    source_transaction_id: prior.as_ref().and_then(|row| row.source_transaction_id),
                    import_run_id: prior.as_ref().and_then(|row| row.import_run_id.as_deref()),
                    consent_connection_id: prior.as_ref().and_then(|row| row.consent_connection_id),
                    account_masked: prior.as_ref().and_then(|row| row.account_masked.as_deref()),
                    reviewer_id: Some(actor),
                    reviewer_decision: Some("reversed"),
                    reviewed_at: Some(reversal.created_at),
                    amount: &reversal.amount,
                    currency: reversal.currency.as_str(),
                    before_amount: before_amount.as_ref(),
                    after_amount: after_amount.as_ref(),
                    booking_date: None,
                    payment_date: Some(reversal.created_at.date_naive()),
                    invoice_date,
                    reversal_of_payment_id: Some(reversal.payment_id),
                    erp_entry_id: None,
                    erp_account_code: None,
                    erp_journal_id: None,
                    erp_posting_path: None,
                    metadata: &trace_metadata,
                },
            )?;
            Ok(outcome)
        })
        .map_err(|error| error.into_http())?;
    Ok(Json(outcome))
}
