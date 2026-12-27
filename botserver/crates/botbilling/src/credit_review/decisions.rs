//! Credit-review dismissal, cancellation and discrepancy decisions (#4389).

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
use crate::receipt_core::ReviewError;
use crate::receipt_trace::{append_trace, ensure_schema as ensure_trace_schema, ReceiptTraceInput};

use super::model::{
    account_allowed, bd_from_minor, credit_revision, err, mask_account, minor_from_bd,
    request_fingerprint, reviewer_from_headers, DiscrepancyRow, IdRow,
};
use super::queries::{self, load_allocations_for_source};
use super::review_store::{
    insert_review, invoice_revision_matches, nonempty_reason, parse_credit_id, stored_response,
    DecisionError, ReviewInsert,
};

pub(crate) async fn dismiss(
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
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));
    let reviewer = reviewer_from_headers(&headers);
    let credit_id = parse_credit_id(&req.credit_id).map_err(DecisionError::into_http)?;
    let idempotency_key = req.idempotency_key.trim();
    if idempotency_key.is_empty() {
        return Err(err(StatusCode::BAD_REQUEST, "idempotency_key is required"));
    }
    let reason = nonempty_reason(req.reason.as_deref(), "Dismissed in invoice review");
    let expected_invoice = req.expected_invoice_revision.clone().unwrap_or_default();
    let expected_credit = req.expected_credit_revision.clone().unwrap_or_default();
    let fingerprint = request_fingerprint(&[
        "dismiss",
        &invoice_id.to_string(),
        &credit_id.to_string(),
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
            let now = Utc::now();
            let zero = bd_from_minor(0);
            let account_masked =
                mask_account(credit_row.account_bank.as_deref(), credit_row.account_number.as_deref());
            let (consent_connection_id, import_run_id) =
                queries::credit_trace_links(tx, branch_id, invoice.bot_id, &credit_row)?;
            let trace_metadata = json!({
                "credit_id": credit_id,
                "action": "dismiss",
                "has_source_reference": credit_row.external_reference.is_some(),
            });
            let operation_id = format!("credit-dismiss:{idempotency_key}");
            append_trace(
                tx,
                &ReceiptTraceInput {
                    id: Uuid::new_v4(),
                    org_id: invoice.org_id,
                    branch_id,
                    bot_id: Some(invoice.bot_id),
                    operation_id: &operation_id,
                    event_type: "receipt.dismissed",
                    actor: reviewer.as_str(),
                    source: "bank_credit_review",
                    reason: Some(reason.as_str()),
                    receipt_id: credit_id,
                    payment_id: None,
                    invoice_id: Some(invoice_id),
                    source_transaction_id: Some(credit_id),
                    import_run_id: import_run_id.as_deref(),
                    consent_connection_id,
                    account_masked: Some(account_masked.as_str()),
                    reviewer_id: Some(reviewer.as_str()),
                    reviewer_decision: Some("dismissed"),
                    reviewed_at: Some(now),
                    amount: &zero,
                    currency: invoice.currency.as_str(),
                    before_amount: Some(&invoice.amount_due),
                    after_amount: Some(&invoice.amount_due),
                    booking_date: Some(credit_row.booked_at.date_naive()),
                    payment_date: None,
                    invoice_date: Some(invoice.issue_date),
                    reversal_of_payment_id: None,
                    erp_entry_id: None,
                    erp_account_code: None,
                    erp_journal_id: None,
                    erp_posting_path: None,
                    metadata: &trace_metadata,
                },
            )?;
            let response = json!({
                "status": "dismissed",
                "action": "dismiss",
                "credit_id": credit_id,
                "invoice_id": invoice_id,
                "before_due_minor": minor_from_bd(&invoice.amount_due),
                "after_due_minor": minor_from_bd(&invoice.amount_due),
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
                    action: "dismiss",
                    reviewer: &reviewer,
                    reason: &reason,
                    idempotency_key,
                    fingerprint: &fingerprint,
                    before_due: &invoice.amount_due,
                    after_due: &invoice.amount_due,
                    allocation_id: None,
                    payment_id: None,
                    response: &response,
                },
            )?;
            Ok(response)
        })
        .map_err(DecisionError::into_http)?;
    Ok(Json(outcome))
}

pub(crate) async fn cancel(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(invoice_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state.pool.get().map_err(|error| {
        err(StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}"))
    })?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));
    let invoice = queries::load_invoice(&mut conn, branch_id, invoice_id, false)?;
    Ok(Json(json!({
        "status": "cancelled",
        "action": "cancel",
        "invoice_id": invoice.id,
        "amount_due_minor": minor_from_bd(&invoice.amount_due),
    })))
}

pub(crate) async fn resolve_discrepancy(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path((invoice_id, discrepancy_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<super::DiscrepancyDecisionRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let decision = req.decision.trim().to_ascii_lowercase();
    let label = match decision.as_str() {
        "accept" | "accept_correction" => "accept_correction",
        "reject" | "reject_correction" | "keep" => "reject_correction",
        _ => {
            return Err(err(
                StatusCode::BAD_REQUEST,
                "decision must be accept or reject",
            ))
        }
    };
    let reason = nonempty_reason(req.reason.as_deref(), "Discrepancy reviewed");
    let mut conn = state.pool.get().map_err(|error| {
        err(StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}"))
    })?;
    ensure_trace_schema(&mut conn).map_err(|error| {
        err(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Trace schema error: {error}"),
        )
    })?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));
    let reviewer = reviewer_from_headers(&headers);
    let idempotency_key = req
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("discrepancy-{discrepancy_id}"));
    let fingerprint =
        request_fingerprint(&["discrepancy", &discrepancy_id.to_string(), label, &reason]);

    let outcome = conn
        .transaction::<Value, DecisionError, _>(|tx| {
            if let Some(previous) =
                stored_response(tx, branch_id, &idempotency_key, &fingerprint)?
            {
                return Ok(previous);
            }
            let locked: Option<IdRow> = diesel::sql_query(
                "SELECT id FROM billing_credit_discrepancies \
                 WHERE id = $1 AND branch_id = $2 FOR UPDATE",
            )
            .bind::<diesel::sql_types::Uuid, _>(discrepancy_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .get_result(tx)
            .optional()?;
            if locked.is_none() {
                return Err(DecisionError::api(
                    StatusCode::NOT_FOUND,
                    "Discrepancy not found",
                ));
            }
            let row: DiscrepancyRow = diesel::sql_query(
                "SELECT id, allocation_id, credit_id, invoice_id, reason, original_amount, \
                 corrected_amount, corrected_status, raised_at, resolved, resolution, \
                 resolved_by, resolved_at FROM billing_credit_discrepancies \
                 WHERE id = $1 AND branch_id = $2",
            )
            .bind::<diesel::sql_types::Uuid, _>(discrepancy_id)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .get_result(tx)?;
            if row.invoice_id.is_some_and(|linked| linked != invoice_id) {
                return Err(DecisionError::api(
                    StatusCode::NOT_FOUND,
                    "Discrepancy not found",
                ));
            }
            if row.resolved {
                return Err(DecisionError::api(
                    StatusCode::CONFLICT,
                    "Discrepancy already resolved",
                ));
            }
            let resolution = format!("{label}:{reason}");
            let updated = diesel::sql_query(
                "UPDATE billing_credit_discrepancies \
                 SET resolved = TRUE, resolution = $2, resolved_by = $3, resolved_at = NOW() \
                 WHERE id = $1 AND branch_id = $4 AND resolved = FALSE",
            )
            .bind::<diesel::sql_types::Uuid, _>(discrepancy_id)
            .bind::<diesel::sql_types::Text, _>(&resolution)
            .bind::<diesel::sql_types::Text, _>(&reviewer)
            .bind::<diesel::sql_types::Uuid, _>(branch_id)
            .execute(tx)?;
            if updated != 1 {
                return Err(DecisionError::api(
                    StatusCode::CONFLICT,
                    "Discrepancy already resolved",
                ));
            }
            let now = Utc::now();
            let invoice = queries::load_invoice(tx, branch_id, invoice_id, false)?;
            let source_credit = queries::load_credit_row(tx, branch_id, row.credit_id, false)?;
            let (consent_connection_id, import_run_id, account_masked, booking_date) =
                match source_credit.as_ref() {
                    Some(credit) if account_allowed(credit, branch_id) => {
                        let (connection, import_run) =
                            queries::credit_trace_links(tx, branch_id, invoice.bot_id, credit)?;
                        (
                            connection,
                            import_run,
                            Some(mask_account(
                                credit.account_bank.as_deref(),
                                credit.account_number.as_deref(),
                            )),
                            Some(credit.booked_at.date_naive()),
                        )
                    }
                    _ => (None, None, None, None),
                };
            let trace_metadata = json!({
                "discrepancy_id": discrepancy_id,
                "allocation_id": row.allocation_id,
                "decision": label,
            });
            let operation_id = format!("discrepancy-resolve:{idempotency_key}");
            append_trace(
                tx,
                &ReceiptTraceInput {
                    id: Uuid::new_v4(),
                    org_id: invoice.org_id,
                    branch_id,
                    bot_id: Some(invoice.bot_id),
                    operation_id: &operation_id,
                    event_type: "receipt.correction_resolved",
                    actor: reviewer.as_str(),
                    source: "bank_correction",
                    reason: Some(reason.as_str()),
                    receipt_id: row.credit_id,
                    payment_id: None,
                    invoice_id: Some(invoice_id),
                    source_transaction_id: Some(row.credit_id),
                    import_run_id: import_run_id.as_deref(),
                    consent_connection_id,
                    account_masked: account_masked.as_deref(),
                    reviewer_id: Some(reviewer.as_str()),
                    reviewer_decision: Some(label),
                    reviewed_at: Some(now),
                    amount: &row.original_amount,
                    currency: invoice.currency.as_str(),
                    before_amount: Some(&row.original_amount),
                    after_amount: row.corrected_amount.as_ref(),
                    booking_date,
                    payment_date: None,
                    invoice_date: Some(invoice.issue_date),
                    reversal_of_payment_id: None,
                    erp_entry_id: None,
                    erp_account_code: None,
                    erp_journal_id: None,
                    erp_posting_path: None,
                    metadata: &trace_metadata,
                },
            )?;
            let response = json!({
                "status": "resolved",
                "action": label,
                "discrepancy_id": discrepancy_id,
                "allocation_id": row.allocation_id,
                "credit_id": row.credit_id,
                "resolution": resolution,
                "reviewer": reviewer,
                "reason": reason,
                "decided_at": now,
            });
            insert_review(
                tx,
                ReviewInsert {
                    branch_id,
                    invoice_id,
                    credit_id: row.credit_id,
                    action: label,
                    reviewer: &reviewer,
                    reason: &reason,
                    idempotency_key: &idempotency_key,
                    fingerprint: &fingerprint,
                    before_due: &row.original_amount,
                    after_due: &row.original_amount,
                    allocation_id: Some(row.allocation_id),
                    payment_id: None,
                    response: &response,
                },
            )?;
            Ok(response)
        })
        .map_err(DecisionError::into_http)?;
    Ok(Json(outcome))
}
