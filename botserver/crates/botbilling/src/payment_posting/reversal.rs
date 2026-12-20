//! #4384 linked payment reversal: restores the invoice balance without
//! deleting the original payment or allocation audit trail.

use axum::http::StatusCode;
use bigdecimal::BigDecimal;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::api_models::{BillingInvoice, BillingPayment, ReversePaymentRequest};
use crate::receipt_core::ReviewError;
use crate::schema::{billing_invoices, billing_payments};

use super::{
    advisory_lock, bd_from_minor, exact_minor_units, payment_status_is_settled,
    request_fingerprint, same_currency, trimmed_limited, PostingContext, PostingError,
};

#[derive(diesel::QueryableByName)]
struct ReversalRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    payment_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    allocation_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    amount: BigDecimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    reason: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    actor: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct AllocationLinkRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    invoice_id: Option<Uuid>,
}

fn reversal_json(row: &ReversalRow) -> Value {
    json!({
        "status": "reversed",
        "reversal_id": row.id,
        "payment_id": row.payment_id,
        "allocation_id": row.allocation_id,
        "invoice_id": row.invoice_id,
        "amount": row.amount.to_string(),
        "currency": row.currency,
        "reason": row.reason,
        "actor": row.actor,
        "reversed_at": row.created_at,
    })
}

fn load_reversal(
    conn: &mut PgConnection,
    branch_id: Uuid,
    operation_key: &str,
) -> Result<Option<ReversalRow>, PostingError> {
    let row = diesel::sql_query(
        "SELECT id, payment_id, allocation_id, invoice_id, amount, currency, \
         reason, actor, created_at \
         FROM billing_payment_reversals \
         WHERE branch_id = $1 AND operation_key = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch_id)
    .bind::<diesel::sql_types::Text, _>(operation_key)
    .get_result(conn)
    .optional()?;
    Ok(row)
}

pub fn reverse_payment(
    conn: &mut PgConnection,
    ctx: &PostingContext,
    payment_id: Uuid,
    req: &ReversePaymentRequest,
) -> Result<Value, PostingError> {
    let now = Utc::now();
    let requested_minor = match req.amount {
        Some(amount) => Some(exact_minor_units(amount, "amount")?),
        None => None,
    };
    let requested_amount = requested_minor.map(bd_from_minor);
    let reason = trimmed_limited(req.reason.as_deref(), 500)
        .unwrap_or_else(|| "Payment reversed by operator".to_string());
    let fallback_key = request_fingerprint(&[
        "reverse_payment",
        &ctx.branch_id.to_string(),
        &payment_id.to_string(),
        &requested_minor
            .map(|minor| minor.to_string())
            .unwrap_or_default(),
    ]);
    let operation_key = trimmed_limited(req.operation_key.as_deref(), 200)
        .unwrap_or_else(|| format!("auto:{fallback_key}"));

    conn.transaction::<Value, PostingError, _>(|tx| {
        advisory_lock(
            tx,
            &format!("payment-op:{}:{}", ctx.branch_id, operation_key),
        )?;
        advisory_lock(
            tx,
            &format!("payment-reverse:{}:{}", ctx.branch_id, payment_id),
        )?;
        if let Some(previous) = load_reversal(tx, ctx.branch_id, &operation_key)? {
            let same_amount = match &requested_amount {
                None => true,
                Some(amount) => amount == &previous.amount,
            };
            if previous.payment_id != payment_id || !same_amount {
                return Err(PostingError::conflict(
                    "operation_key was already used for a different reversal",
                ));
            }
            return Ok(reversal_json(&previous));
        }

        let locked: Option<IdRow> = diesel::sql_query(
            "SELECT id FROM billing_payments \
             WHERE id = $1 AND branch_id = $2 FOR UPDATE",
        )
        .bind::<diesel::sql_types::Uuid, _>(payment_id)
        .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
        .get_result(tx)
        .optional()?;
        if locked.map(|row| row.id) != Some(payment_id) {
            return Err(PostingError::api(
                StatusCode::NOT_FOUND,
                "Payment not found",
            ));
        }
        let payment = billing_payments::table
            .filter(billing_payments::id.eq(payment_id))
            .filter(billing_payments::branch_id.eq(ctx.branch_id))
            .first::<BillingPayment>(tx)?;
        if !payment_status_is_settled(&payment.status)
            || payment.refunded_at.is_some()
            || payment.currency.trim().is_empty()
        {
            return Err(PostingError::conflict(
                "payment is already reversed or not settled",
            ));
        }
        let reversal_amount = payment.amount.clone();
        if reversal_amount <= BigDecimal::from(0) {
            return Err(ReviewError::InvalidAmount.into());
        }
        if let Some(amount) = &requested_amount {
            if amount != &reversal_amount {
                return Err(PostingError::api(
                    StatusCode::BAD_REQUEST,
                    "partial reversals are not supported",
                ));
            }
        }

        let allocation: Option<AllocationLinkRow> = diesel::sql_query(
            "SELECT id, invoice_id FROM billing_payment_allocations \
             WHERE branch_id = $1 AND payment_id = $2 LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(payment_id)
        .get_result(tx)
        .optional()?;
        let allocation_id = allocation.as_ref().map(|row| row.id);
        let invoice_id = allocation.as_ref().and_then(|row| row.invoice_id);

        if let Some(invoice_id) = invoice_id {
            let invoice_locked: Option<IdRow> = diesel::sql_query(
                "SELECT id FROM billing_invoices \
                 WHERE id = $1 AND branch_id = $2 FOR UPDATE",
            )
            .bind::<diesel::sql_types::Uuid, _>(invoice_id)
            .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
            .get_result(tx)
            .optional()?;
            if invoice_locked.is_none() {
                return Err(PostingError::conflict(
                    "the allocation invoice is no longer available",
                ));
            }
            let invoice = billing_invoices::table
                .filter(billing_invoices::id.eq(invoice_id))
                .filter(billing_invoices::branch_id.eq(ctx.branch_id))
                .first::<BillingInvoice>(tx)?;
            if !same_currency(&invoice.currency, &payment.currency) {
                return Err(ReviewError::CurrencyMismatch.into());
            }
            if invoice.amount_paid < reversal_amount {
                return Err(PostingError::conflict(
                    "reversal exceeds the amount applied to this invoice",
                ));
            }
            let new_paid = &invoice.amount_paid - &reversal_amount;
            let mut new_due = &invoice.total - &new_paid;
            if new_due < BigDecimal::from(0) {
                new_due = BigDecimal::from(0);
            }
            let new_status = if new_due <= BigDecimal::from(0) {
                "paid".to_string()
            } else if new_paid > BigDecimal::from(0) {
                "partial".to_string()
            } else if invoice.sent_at.is_some() {
                "sent".to_string()
            } else {
                "draft".to_string()
            };
            let paid_at = if new_status == "paid" {
                Some(invoice.paid_at.unwrap_or(now))
            } else {
                None
            };
            let updated_rows = diesel::update(
                billing_invoices::table
                    .filter(billing_invoices::id.eq(invoice_id))
                    .filter(billing_invoices::branch_id.eq(ctx.branch_id))
                    .filter(billing_invoices::updated_at.eq(invoice.updated_at)),
            )
            .set((
                billing_invoices::amount_paid.eq(new_paid),
                billing_invoices::amount_due.eq(new_due),
                billing_invoices::status.eq(new_status),
                billing_invoices::paid_at.eq(paid_at),
                billing_invoices::updated_at.eq(now),
            ))
            .execute(tx)?;
            if updated_rows != 1 {
                return Err(ReviewError::StaleView.into());
            }
            if let Some(allocation_id) = allocation_id {
                diesel::sql_query(
                    "UPDATE billing_payment_allocations SET status = 'reversed' \
                     WHERE id = $1 AND branch_id = $2 AND payment_id = $3",
                )
                .bind::<diesel::sql_types::Uuid, _>(allocation_id)
                .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
                .bind::<diesel::sql_types::Uuid, _>(payment_id)
                .execute(tx)?;
            }
        }

        diesel::update(
            billing_payments::table
                .filter(billing_payments::id.eq(payment_id))
                .filter(billing_payments::branch_id.eq(ctx.branch_id)),
        )
        .set((
            billing_payments::status.eq("reversed"),
            billing_payments::refunded_at.eq(Some(now)),
            billing_payments::refund_amount.eq(Some(reversal_amount.clone())),
        ))
        .execute(tx)?;

        let reversal_id = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO billing_payment_reversals \
             (id, branch_id, payment_id, allocation_id, invoice_id, operation_key, \
              amount, currency, reason, actor, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind::<diesel::sql_types::Uuid, _>(reversal_id)
        .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
        .bind::<diesel::sql_types::Uuid, _>(payment_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(allocation_id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(invoice_id)
        .bind::<diesel::sql_types::Text, _>(&operation_key)
        .bind::<diesel::sql_types::Numeric, _>(&reversal_amount)
        .bind::<diesel::sql_types::Text, _>(&payment.currency)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(reason.as_str()))
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(Some(ctx.actor.as_str()))
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .execute(tx)?;

        let row = ReversalRow {
            id: reversal_id,
            payment_id,
            allocation_id,
            invoice_id,
            amount: reversal_amount,
            currency: payment.currency,
            reason: Some(reason),
            actor: Some(ctx.actor.clone()),
            created_at: now,
        };
        Ok(reversal_json(&row))
    })
}
