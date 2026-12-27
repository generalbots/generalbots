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
use crate::payment_posting::{
    commit_new_payment_allocation, link_existing_allocation, ExistingPaymentAllocation,
    NewPaymentAllocation,
};
use crate::receipt_core::{preview_allocation, ConfirmationEffect, ReviewError};
use crate::receipt_trace::{append_trace, ensure_schema as ensure_trace_schema, ReceiptTraceInput};

use super::model::{
    account_allowed, bd_from_minor, credit_from_row, credit_revision, err, existing_payments,
    invoice_to_core, minor_from_bd, request_fingerprint, safe_payer_reference, IdRow,
};
use super::queries::{self, load_allocations_for_source};
use super::review_store::{
    insert_review, invoice_revision_matches, nonempty_reason, parse_credit_id, stored_response,
    DecisionError, ReviewInsert,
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
    ensure_trace_schema(&mut conn).map_err(|error| {
        err(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Trace schema error: {error}"),
        )
    })?;
    let context = crate::payment_posting::resolve_posting_context(
        &headers,
        &mut conn,
        &state.pool,
        &state.get_default_bot,
    )
    .map_err(|error| error.into_http())?;
    let branch_id = context.branch_id;
    let reviewer = context.actor;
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
            if !super::model::incoming_credit_allowed(&credit_row) {
                return Err(DecisionError::api(
                    StatusCode::CONFLICT,
                    ReviewError::CreditNotPosted.to_string(),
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
            let credit_source = credit_id.to_string();
            let allocation_identity = format!("bank_credit:{credit_id}");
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
                    .get_result(tx)
                    .optional()?;
                    if existing_link.is_some() {
                        return Err(DecisionError::api(
                            StatusCode::CONFLICT,
                            ReviewError::AlreadyAllocated.to_string(),
                        ));
                    }
                    link_existing_allocation(
                        tx,
                        ExistingPaymentAllocation {
                            branch_id,
                            invoice_id,
                            payment_id: payment_uuid,
                            allocation_id,
                            allocation_identity: &allocation_identity,
                            source_type: "bank_credit",
                            source_transaction_id: Some(&credit_source),
                            amount: &amount_bd,
                            currency: &invoice.currency,
                            actor: &reviewer,
                            reason: &reason,
                            old_amount_paid: &old_paid,
                            new_amount_paid: &old_paid,
                            old_amount_due: &old_due,
                            new_amount_due: &old_due,
                            now,
                        },
                    )?;
                    (
                        payment_uuid,
                        "linked_existing_evidence",
                        invoice.clone(),
                        minor_from_bd(&old_due),
                    )
                }
                ConfirmationEffect::PostNewPayment { .. } => {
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
                    let committed = commit_new_payment_allocation(
                        tx,
                        NewPaymentAllocation {
                            branch_id,
                            invoice: &invoice,
                            payment: &payment,
                            allocation_id,
                            allocation_identity: &allocation_identity,
                            source_type: "bank_credit",
                            source_transaction_id: Some(&credit_source),
                            amount: &amount_bd,
                            currency: &invoice.currency,
                            actor: &reviewer,
                            reason: &reason,
                            now,
                        },
                    )?;
                    (
                        payment_uuid,
                        "new_payment",
                        committed.updated_invoice,
                        minor_from_bd(&committed.after_due),
                    )
                }
            };
            let trace_id = Uuid::new_v4();
            let (consent_connection_id, import_run_id) =
                queries::credit_trace_links(tx, branch_id, invoice.bot_id, &credit_row)?;
            let account_masked =
                super::model::mask_account(credit_row.account_bank.as_deref(), credit_row.account_number.as_deref());
            let after_due_bd = bd_from_minor(after_due_minor);
            let booking_date = Some(credit_row.booked_at.date_naive());
            let payment_date = Some(now.date_naive());
            let invoice_date = Some(invoice.issue_date);
            let trace_metadata = json!({
                "credit_id": credit_id,
                "allocation_id": allocation_id,
                "payment_id": payment_id,
                "effect": effect,
                "has_source_reference": credit_row.external_reference.is_some(),
            });
            let operation_id = format!("credit-review:{idempotency_key}");
            append_trace(
                tx,
                &ReceiptTraceInput {
                    id: trace_id,
                    org_id: invoice.org_id,
                    branch_id,
                    bot_id: Some(invoice.bot_id),
                    operation_id: &operation_id,
                    event_type: if effect == "linked_existing_evidence" {
                        "receipt.evidence_linked"
                    } else {
                        "receipt.confirmed"
                    },
                    actor: reviewer.as_str(),
                    source: "bank_credit_review",
                    reason: Some(reason.as_str()),
                    receipt_id: payment_id,
                    payment_id: Some(payment_id),
                    invoice_id: Some(invoice_id),
                    source_transaction_id: Some(credit_id),
                    import_run_id: import_run_id.as_deref(),
                    consent_connection_id,
                    account_masked: Some(account_masked.as_str()),
                    reviewer_id: Some(reviewer.as_str()),
                    reviewer_decision: Some("confirmed"),
                    reviewed_at: Some(now),
                    amount: &amount_bd,
                    currency: invoice.currency.as_str(),
                    before_amount: Some(&old_due),
                    after_amount: Some(&after_due_bd),
                    booking_date,
                    payment_date,
                    invoice_date,
                    reversal_of_payment_id: None,
                    erp_entry_id: None,
                    erp_account_code: None,
                    erp_journal_id: None,
                    erp_posting_path: None,
                    metadata: &trace_metadata,
                },
            )?;
            let response = json!({
                "status": "confirmed",
                "action": "confirm",
                "credit_id": credit_id,
                "allocation_id": allocation_id,
                "payment_id": payment_id,
                "trace_id": trace_id,
                "erp_projection": "unposted_unmapped",
                "effect": effect,
                "invoice": updated_invoice,
                "before_due_minor": minor_from_bd(&old_due),
                "after_due_minor": after_due_minor,
                "reviewer": reviewer,
                "reason": reason,
                "decided_at": now,
            });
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
