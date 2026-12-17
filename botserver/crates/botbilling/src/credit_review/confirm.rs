//! Atomic confirmation of an imported credit against an invoice (#4389).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use chrono::Utc;
use diesel::prelude::*;
use diesel::OptionalExtension;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::api::BillingApiState;
use crate::api_models::{generate_payment_number, BillingPayment};
use crate::receipt_core::{preview_allocation, ConfirmationEffect, ReviewError};
use crate::schema::{billing_invoices, billing_payments};

use super::model::{
    account_allowed, bd_from_minor, credit_from_row, credit_revision, err, existing_payments,
    invoice_to_core, minor_from_bd, request_fingerprint, reviewer_from_headers,
    safe_payer_reference, IdRow,
};
use super::queries::{self, load_allocations_for_source};
use super::review_store::{
    insert_allocation, insert_review, invoice_revision_matches, nonempty_reason, parse_credit_id,
    stored_response, DecisionError, ReviewInsert,
};

pub(crate) async fn confirm(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(invoice_id): Path<Uuid>,
    Json(req): Json<super::CreditDecisionRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|error| {
        err(StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}"))
    })?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));
    let reviewer = reviewer_from_headers(&headers);
    let credit_id = parse_credit_id(&req.credit_id).map_err(DecisionError::into_http)?;
    let idempotency_key = req.idempotency_key.trim();
    if idempotency_key.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "idempotency_key is required"));
    }
    let reason = nonempty_reason(req.reason.as_deref(), "Confirmed in invoice review");
    let requested_amount = req.amount_minor.unwrap_or(0);
    let expected_invoice = req.expected_invoice_revision.clone().unwrap_or_default();
    let expected_credit = req.expected_credit_revision.clone().unwrap_or_default();
    let fingerprint = request_fingerprint(&[
        "confirm",
        &invoice_id.to_string(),
        &credit_id.to_string(),
        &requested_amount.to_string(),
        &expected_invoice,
        &expected_credit,
        &reason,
    ]);

    let outcome = conn
        .transaction::<Value, DecisionError, _>(|tx| {
            if let Some(previous) =
                stored_response(tx, branch_id, idempotency_key, &fingerprint)?
            {
                return Ok(previous);
            }
            let invoice = queries::load_invoice(tx, branch_id, invoice_id, true)?;
            let Some(credit_row) =
                queries::load_credit_row(tx, branch_id, credit_id, true)?
            else {
                return Err(DecisionError::api(
                    StatusCode::NOT_FOUND,
                    ReviewError::CreditNotFound.to_string(),
                ));
            };
            if !account_allowed(&credit_row, branch_id) {
                return Err(DecisionError::api(
                    StatusCode::NOT_FOUND,
                    ReviewError::CreditNotFound.to_string(),
                ));
            }
            if let Some(previous) =
                stored_response(tx, branch_id, idempotency_key, &fingerprint)?
            {
                return Ok(previous);
            }
            if !invoice_revision_matches(&expected_invoice, &invoice.updated_at) {
                return Err(DecisionError::api(
                    StatusCode::CONFLICT,
                    ReviewError::StaleView.to_string(),
                ));
            }
            if !expected_credit.trim().is_empty()
                && expected_credit.trim() != credit_revision(&credit_row)
            {
                return Err(DecisionError::api(
                    StatusCode::CONFLICT,
                    ReviewError::StaleView.to_string(),
                ));
            }
            if !load_allocations_for_source(tx, branch_id, &credit_id.to_string())?.is_empty() {
                return Err(DecisionError::api(
                    StatusCode::CONFLICT,
                    ReviewError::AlreadyAllocated.to_string(),
                ));
            }
            let payments = queries::load_payments(tx, branch_id)?;
            let core_payments = existing_payments(&payments);
            let mut core_credit = credit_from_row(&credit_row, 0, None);
            core_credit.branch_id = branch_id.to_string();
            let core_invoice = invoice_to_core(&invoice);
            let amount_minor = if req.amount_minor.is_some() {
                requested_amount
            } else {
                core_credit.amount_minor
            };
            let preview =
                preview_allocation(&core_invoice, &core_credit, amount_minor, &core_payments)?;

            let now = Utc::now();
            let amount_bd = bd_from_minor(amount_minor);
            let old_paid = invoice.amount_paid.clone();
            let old_due = invoice.amount_due.clone();
            let allocation_id = Uuid::new_v4();
            let (payment_id, effect, updated_invoice, after_due_minor) = match &preview.effect {
                ConfirmationEffect::LinkExistingEvidence { payment_id } => {
                    let payment_uuid = Uuid::parse_str(payment_id).map_err(|_| {
                        DecisionError::api(
                            StatusCode::CONFLICT,
                            ReviewError::ExistingPaymentEvidenceMismatch.to_string(),
                        )
                    })?;
                    let payment = payments
                        .iter()
                        .find(|payment| payment.id == payment_uuid)
                        .ok_or_else(|| {
                            DecisionError::api(
                                StatusCode::CONFLICT,
                                ReviewError::ExistingPaymentEvidenceMismatch.to_string(),
                            )
                        })?;
                    if payment.branch_id != branch_id
                        || !payment.currency.eq_ignore_ascii_case(&invoice.currency)
                        || payment.amount != amount_bd
                        || payment.refunded_at.is_some()
                        || matches!(
                            payment.status.trim().to_ascii_lowercase().as_str(),
                            "failed" | "refunded" | "reversed" | "void" | "voided"
                        )
                        || payment
                            .invoice_id
                            .is_some_and(|linked| linked != invoice_id)
                    {
                        return Err(DecisionError::api(
                            StatusCode::CONFLICT,
                            ReviewError::ExistingPaymentEvidenceMismatch.to_string(),
                        ));
                    }
                    let existing_link: Option<IdRow> = diesel::sql_query(
                        "SELECT payment_id AS id FROM billing_payment_allocations \
                         WHERE branch_id = $1 AND payment_id = $2 LIMIT 1",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(branch_id)
                    .bind::<diesel::sql_types::Uuid, _>(payment_uuid)
                    .optional()?;
                    if existing_link.is_some() {
                        return Err(DecisionError::api(
                            StatusCode::CONFLICT,
                            ReviewError::AlreadyAllocated.to_string(),
                        ));
                    }
                    insert_allocation(
                        tx,
                        allocation_id,
                        branch_id,
                        invoice_id,
                        payment_uuid,
                        credit_id,
                        &amount_bd,
                        &invoice.currency,
                        &reviewer,
                        &reason,
                        &old_paid,
                        &old_paid,
                        &old_due,
                        &old_due,
                    )?;
                    (
                        payment_uuid,
                        "linked_existing_evidence",
                        invoice.clone(),
                        minor_from_bd(&old_due),
                    )
                }
                ConfirmationEffect::PostNewPayment {
                    invoice_new_paid_minor,
                    invoice_new_due_minor,
                    ..
                } => {
                    let payment_uuid = Uuid::new_v4();
                    let payment = BillingPayment {
                        id: payment_uuid,
                        org_id: invoice.org_id,
                        bot_id: invoice.bot_id,
                        invoice_id: Some(invoice_id),
                        payment_number: generate_payment_number(tx, branch_id),
                        amount: amount_bd.clone(),
                        currency: invoice.currency.trim().to_ascii_uppercase(),
                        payment_method: "bank".to_string(),
                        payment_reference: credit_row.external_reference.clone(),
                        status: "completed".to_string(),
                        payer_name: safe_payer_reference(&credit_row),
                        payer_email: None,
                        notes: Some("Confirmed from imported bank credit".to_string()),
                        paid_at: now,
                        refunded_at: None,
                        refund_amount: None,
                        created_at: now,
                        branch_id,
                    };
                    diesel::insert_into(billing_payments::table)
                        .values(&payment)
                        .execute(tx)?;
                    let new_paid = old_paid.clone() + amount_bd.clone();
                    let new_due = old_due.clone() - amount_bd.clone();
                    let new_status = if *invoice_new_due_minor <= 0 {
                        "paid"
                    } else if *invoice_new_paid_minor > 0 {
                        "partial"
                    } else {
                        invoice.status.as_str()
                    };
                    let paid_at = if new_status == "paid" {
                        Some(now)
                    } else {
                        invoice.paid_at.clone()
                    };
                    diesel::update(
                        billing_invoices::table
                            .filter(billing_invoices::id.eq(invoice_id))
                            .filter(billing_invoices::branch_id.eq(branch_id)),
                    )
                    .set((
                        billing_invoices::amount_paid.eq(new_paid.clone()),
                        billing_invoices::amount_due.eq(new_due.clone()),
                        billing_invoices::status.eq(new_status.to_string()),
                        billing_invoices::paid_at.eq(paid_at),
                        billing_invoices::updated_at.eq(now),
                    ))
                    .execute(tx)?;
                    insert_allocation(
                        tx,
                        allocation_id,
                        branch_id,
                        invoice_id,
                        payment_uuid,
                        credit_id,
                        &amount_bd,
                        &invoice.currency,
                        &reviewer,
                        &reason,
                        &old_paid,
                        &new_paid,
                        &old_due,
                        &new_due,
                    )?;
                    let mut updated = invoice.clone();
                    updated.amount_paid = new_paid;
                    updated.amount_due = new_due;
                    updated.status = new_status.to_string();
                    updated.paid_at = paid_at;
                    updated.updated_at = now;
                    (
                        payment_uuid,
                        "new_payment",
                        updated,
                        *invoice_new_due_minor,
                    )
                }
            };
            let response = json!({
                "status": "confirmed",
                "action": "confirm",
                "credit_id": credit_id,
                "allocation_id": allocation_id,
                "payment_id": payment_id,
                "effect": effect,
                "invoice": updated_invoice,
                "before_due_minor": minor_from_bd(&old_due),
                "after_due_minor": after_due_minor,
                "reviewer": reviewer,
                "reason": reason,
                "decided_at": now,
            });
            let after_due_bd = bd_from_minor(after_due_minor);
            insert_review(
                tx,
                ReviewInsert {
                    branch_id,
                    invoice_id,
                    credit_id,
                    action: "confirm",
                    reviewer: &reviewer,
                    reason: &reason,
                    idempotency_key,
                    fingerprint: &fingerprint,
                    before_due: &old_due,
                    after_due: &after_due_bd,
                    allocation_id: Some(allocation_id),
                    payment_id: Some(payment_id),
                    response: &response,
                },
            )?;
            Ok(response)
        })
        .map_err(DecisionError::into_http)?;
    Ok(Json(outcome))
}
