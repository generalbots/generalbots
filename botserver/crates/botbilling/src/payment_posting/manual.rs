//! #4384 retry-safe manual payment posting with one invoice lock and one
//! transaction for payment, allocation, balance, status and audit evidence.

use axum::http::StatusCode;
use chrono::Utc;
use diesel::prelude::*;
use diesel::OptionalExtension;
use uuid::Uuid;

use crate::api_models::{
    generate_payment_number, BillingInvoice, BillingPayment, RecordPaymentRequest,
};
use crate::receipt_core::ReviewError;
use crate::schema::{billing_invoices, billing_payments};

use super::allocation::{commit_new_payment_allocation, validate_invoice_for_posting};
use super::{
    advisory_lock, bd_from_minor, exact_minor_units, payment_status_is_settled,
    request_fingerprint, revision_matches, same_currency, trimmed_limited, NewPaymentAllocation,
    PostingContext, PostingError,
};

#[derive(diesel::QueryableByName)]
struct OperationRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    payment_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    request_fingerprint: String,
}

#[derive(diesel::QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

pub fn record_manual_payment(
    conn: &mut PgConnection,
    ctx: &PostingContext,
    req: &RecordPaymentRequest,
) -> Result<BillingPayment, PostingError> {
    let now = Utc::now();
    let amount_minor = exact_minor_units(req.amount, "amount")?;
    let amount_bd = bd_from_minor(amount_minor);
    let reference = trimmed_limited(req.payment_reference.as_deref(), 255);
    let normalized_reference = reference.as_ref().map(|text| text.to_ascii_lowercase());
    let method = trimmed_limited(req.payment_method.as_deref(), 50)
        .unwrap_or_else(|| "other".to_string());
    let requested_currency = trimmed_limited(req.currency.as_deref(), 16)
        .map(|value| value.to_ascii_uppercase());
    if let Some(currency) = &requested_currency {
        if currency.chars().count() != 3
            || !currency.chars().all(|character| character.is_ascii_alphabetic())
        {
            return Err(PostingError::api(
                StatusCode::BAD_REQUEST,
                "currency must be a 3-letter code",
            ));
        }
    }
    let reason = trimmed_limited(req.reason.as_deref(), 500)
        .unwrap_or_else(|| "Manual payment allocation".to_string());
    let branch_text = ctx.branch_id.to_string();
    let invoice_text = req
        .invoice_id
        .map(|id| id.to_string())
        .unwrap_or_default();
    let amount_text = amount_minor.to_string();
    let currency_text = requested_currency.clone().unwrap_or_default();
    let method_text = method.to_ascii_lowercase();
    let reference_text = normalized_reference.clone().unwrap_or_default();
    let payer_text = req
        .payer_email
        .as_deref()
        .map(str::trim)
        .unwrap_or("")
        .to_ascii_lowercase();
    let fingerprint = request_fingerprint(&[
        "manual_payment",
        &branch_text,
        &invoice_text,
        &amount_text,
        &currency_text,
        &method_text,
        &reference_text,
        &payer_text,
    ]);
    let operation_key = trimmed_limited(req.operation_key.as_deref(), 200)
        .unwrap_or_else(|| format!("auto:{fingerprint}"));

    conn.transaction::<BillingPayment, PostingError, _>(|tx| {
        advisory_lock(
            tx,
            &format!("payment-op:{}:{}", ctx.branch_id, operation_key),
        )?;
        if let Some(reference) = &normalized_reference {
            advisory_lock(
                tx,
                &format!("payment-ref:{}:{}", ctx.branch_id, reference),
            )?;
        }

        let existing_operation: Option<OperationRow> = diesel::sql_query(
            "SELECT payment_id, request_fingerprint FROM billing_payment_operations \
             WHERE branch_id = $1 AND operation_key = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
        .bind::<diesel::sql_types::Text, _>(&operation_key)
        .get_result(tx)
        .optional()?;
        if let Some(operation) = existing_operation {
            if operation.request_fingerprint != fingerprint {
                return Err(PostingError::conflict(
                    "operation_key was already used for a different payment",
                ));
            }
            let payment = billing_payments::table
                .filter(billing_payments::id.eq(operation.payment_id))
                .filter(billing_payments::branch_id.eq(ctx.branch_id))
                .first::<BillingPayment>(tx)
                .optional()?
                .ok_or_else(|| {
                    PostingError::conflict("payment operation receipt is no longer available")
                })?;
            return Ok(payment);
        }

        let invoice = match req.invoice_id {
            Some(invoice_id) => {
                let locked: Option<IdRow> = diesel::sql_query(
                    "SELECT id FROM billing_invoices \
                     WHERE id = $1 AND branch_id = $2 FOR UPDATE",
                )
                .bind::<diesel::sql_types::Uuid, _>(invoice_id)
                .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
                .get_result(tx)
                .optional()?;
                if locked.is_none() {
                    return Err(PostingError::api(
                        StatusCode::NOT_FOUND,
                        "Invoice not found",
                    ));
                }
                let invoice = billing_invoices::table
                    .filter(billing_invoices::id.eq(invoice_id))
                    .filter(billing_invoices::branch_id.eq(ctx.branch_id))
                    .first::<BillingInvoice>(tx)?;
                if !revision_matches(
                    req.expected_invoice_revision.as_deref(),
                    &invoice.updated_at,
                ) {
                    return Err(ReviewError::StaleView.into());
                }
                if let Some(requested) = &requested_currency {
                    if !same_currency(requested, &invoice.currency) {
                        return Err(PostingError::api(
                            StatusCode::BAD_REQUEST,
                            "currency does not match the invoice",
                        ));
                    }
                }
                Some(invoice)
            }
            None => None,
        };
        let payment_currency = invoice
            .as_ref()
            .map(|found| found.currency.trim().to_ascii_uppercase())
            .unwrap_or_else(|| {
                requested_currency
                    .clone()
                    .unwrap_or_else(|| "USD".to_string())
            });
        if let Some(found) = invoice.as_ref() {
            validate_invoice_for_posting(
                found,
                ctx.branch_id,
                &amount_bd,
                &payment_currency,
            )?;
        }

        if let (Some(reference), Some(normalized)) = (&reference, &normalized_reference) {
            let existing_id: Option<IdRow> = diesel::sql_query(
                "SELECT id FROM billing_payments \
                 WHERE branch_id = $1 AND payment_reference IS NOT NULL \
                   AND lower(btrim(payment_reference)) = lower($2) \
                 ORDER BY created_at DESC, id ASC LIMIT 1 FOR UPDATE",
            )
            .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
            .bind::<diesel::sql_types::Text, _>(reference)
            .get_result(tx)
            .optional()?;
            if let Some(row) = existing_id {
                let existing = billing_payments::table
                    .filter(billing_payments::id.eq(row.id))
                    .filter(billing_payments::branch_id.eq(ctx.branch_id))
                    .first::<BillingPayment>(tx)
                    .optional()?;
                if let Some(existing) = existing {
                    if existing.invoice_id == req.invoice_id
                        && existing.amount == amount_bd
                        && same_currency(&existing.currency, &payment_currency)
                        && payment_status_is_settled(&existing.status)
                        && existing.refunded_at.is_none()
                    {
                        return Ok(existing);
                    }
                }
                return Err(PostingError::conflict(
                    "payment reference was already used for a different payment",
                ));
            }
            let allocated: Option<IdRow> = diesel::sql_query(
                "SELECT id FROM billing_payment_allocations \
                 WHERE branch_id = $1 AND source_type = 'manual' \
                   AND source_transaction_id = $2 LIMIT 1",
            )
            .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
            .bind::<diesel::sql_types::Text, _>(normalized)
            .get_result(tx)
            .optional()?;
            if allocated.is_some() {
                return Err(PostingError::conflict(
                    "payment reference was already used for a different payment",
                ));
            }
        }

        let payment = BillingPayment {
            id: Uuid::new_v4(),
            org_id: ctx.org_id,
            bot_id: ctx.bot_id,
            branch_id: ctx.branch_id,
            invoice_id: req.invoice_id,
            payment_number: generate_payment_number(tx, ctx.branch_id),
            amount: amount_bd.clone(),
            currency: payment_currency.clone(),
            payment_method: method.clone(),
            status: "completed".to_string(),
            paid_at: now,
            created_at: now,
            payment_reference: reference.clone(),
            payer_name: trimmed_limited(req.payer_name.as_deref(), 255),
            payer_email: trimmed_limited(req.payer_email.as_deref(), 255),
            notes: req.notes.clone(),
            refunded_at: None,
            refund_amount: None,
        };
        let allocation_id = Uuid::new_v4();
        let allocation_identity = format!("manual:{operation_key}");
        let recorded_allocation = if let Some(found) = invoice.as_ref() {
            commit_new_payment_allocation(
                tx,
                NewPaymentAllocation {
                    branch_id: ctx.branch_id,
                    invoice: found,
                    payment: &payment,
                    allocation_id,
                    allocation_identity: &allocation_identity,
                    source_type: "manual",
                    source_transaction_id: normalized_reference.as_deref(),
                    amount: &amount_bd,
                    currency: &payment_currency,
                    actor: &ctx.actor,
                    reason: &reason,
                    now,
                },
            )?;
            Some(allocation_id)
        } else {
            diesel::insert_into(billing_payments::table)
                .values(&payment)
                .execute(tx)?;
            None
        };
        diesel::sql_query(
            "INSERT INTO billing_payment_operations \
             (branch_id, operation_key, payment_id, allocation_id, invoice_id, \
              request_fingerprint, actor, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind::<diesel::sql_types::Uuid, _>(ctx.branch_id)
        .bind::<diesel::sql_types::Text, _>(&operation_key)
        .bind::<diesel::sql_types::Uuid, _>(payment.id)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(recorded_allocation)
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(req.invoice_id)
        .bind::<diesel::sql_types::Text, _>(&fingerprint)
        .bind::<diesel::sql_types::Text, _>(&ctx.actor)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .execute(tx)?;
        Ok(payment)
    })
}
