//! Imported bank-credit review against invoice balances (#4389).
//!
//! Suggestions, previews and the review panel are read-only. Only an explicit
//! reviewer confirmation posts a payment or links existing evidence, inside one
//! transaction with idempotency and revision checks.

mod confirm;
mod decisions;
mod model;
mod queries;
mod review_store;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::api::BillingApiState;
use crate::receipt_core::{
    preview_allocation, suggest_credits, AllocationPreview, ConfirmationEffect, Credit, ReviewError,
};

use model::{
    bd_from_minor, credit_from_row, credit_revision, err, existing_payments, invoice_to_core,
    mask_account, minor_from_bd, reviewer_from_headers,
};

#[derive(Debug, Deserialize)]
pub(crate) struct CreditDecisionRequest {
    pub credit_id: String,
    #[serde(default)]
    pub amount_minor: Option<i64>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default, alias = "invoice_revision")]
    pub expected_invoice_revision: Option<String>,
    #[serde(default, alias = "credit_revision")]
    pub expected_credit_revision: Option<String>,
    #[serde(default)]
    pub idempotency_key: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct PreviewRequest {
    pub credit_id: String,
    #[serde(default)]
    pub amount_minor: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct DiscrepancyDecisionRequest {
    pub decision: String,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
}

pub fn configure_credit_review_routes() -> Router<Arc<BillingApiState>> {
    Router::new()
        .route(
            "/api/billing/invoices/:id/credit-review",
            get(get_credit_review),
        )
        .route(
            "/api/billing/invoices/:id/credit-review/preview",
            post(preview_credit),
        )
        .route(
            "/api/billing/invoices/:id/credit-review/confirm",
            post(confirm::confirm),
        )
        .route(
            "/api/billing/invoices/:id/credit-review/dismiss",
            post(decisions::dismiss),
        )
        .route(
            "/api/billing/invoices/:id/credit-review/cancel",
            post(decisions::cancel),
        )
        .route(
            "/api/billing/invoices/:id/credit-review/discrepancies/:discrepancy_id/resolve",
            post(decisions::resolve_discrepancy),
        )
}

fn review_error(error: ReviewError) -> (StatusCode, String) {
    let status = match error {
        ReviewError::InvoiceNotFound
        | ReviewError::CreditNotFound
        | ReviewError::BranchMismatch => StatusCode::NOT_FOUND,
        ReviewError::InvalidAmount => StatusCode::BAD_REQUEST,
        _ => StatusCode::CONFLICT,
    };
    err(status, error.to_string())
}

fn parse_uuid(raw: &str, field: &str) -> Result<Uuid, (StatusCode, String)> {
    Uuid::parse_str(raw.trim())
        .map_err(|_| err(StatusCode::BAD_REQUEST, format!("{field} must be a UUID")))
}

fn preview_json(preview: &AllocationPreview, before_paid_minor: i64) -> Value {
    let (effect, payment_id, after_paid_minor) = match &preview.effect {
        ConfirmationEffect::PostNewPayment {
            invoice_new_paid_minor,
            ..
        } => ("new_payment", None, *invoice_new_paid_minor),
        ConfirmationEffect::LinkExistingEvidence { payment_id } => (
            "linked_existing_evidence",
            Some(payment_id.clone()),
            before_paid_minor,
        ),
    };
    json!({
        "credit_id": preview.credit_id,
        "invoice_id": preview.invoice_id,
        "amount_minor": preview.amount_minor,
        "amount": bd_from_minor(preview.amount_minor).to_string(),
        "currency": preview.currency,
        "before_due_minor": preview.before_due_minor,
        "after_due_minor": preview.after_due_minor,
        "before_due": bd_from_minor(preview.before_due_minor).to_string(),
        "after_due": bd_from_minor(preview.after_due_minor).to_string(),
        "before_paid_minor": before_paid_minor,
        "after_paid_minor": after_paid_minor,
        "before_status": preview.before_status,
        "after_status": preview.after_status,
        "effect": effect,
        "payment_id": payment_id,
    })
}

pub(crate) async fn get_credit_review(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(invoice_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = state
        .pool
        .get()
        .map_err(|error| err(StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}")))?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));
    let invoice = queries::load_invoice(&mut conn, branch_id, invoice_id, false)?;
    queries::detect_corrections(&mut conn, branch_id, invoice_id)?;

    let credit_rows = queries::load_credit_rows(&mut conn, branch_id, &invoice.currency)?;
    let payments = queries::load_payments(&mut conn, branch_id)?;
    let core_payments = existing_payments(&payments);
    let all_allocations = queries::load_allocations(&mut conn, branch_id, None)?;
    let mut allocated_by_source: HashMap<String, &model::AllocationRow> = HashMap::new();
    for allocation in &all_allocations {
        if let Some(source) = allocation.source_transaction_id.as_deref() {
            allocated_by_source.entry(source.to_string()).or_insert(allocation);
        }
    }
    let reviews = queries::load_reviews(&mut conn, branch_id, invoice_id)?;
    let dismissed: HashSet<Uuid> = reviews
        .iter()
        .filter(|review| review.action == "dismiss")
        .map(|review| review.credit_id)
        .collect();

    let core_invoice = invoice_to_core(&invoice);
    let mut row_by_credit: HashMap<String, &model::CreditRow> = HashMap::new();
    let mut core_credits: Vec<Credit> = Vec::new();
    for row in &credit_rows {
        if dismissed.contains(&row.id) {
            continue;
        }
        let source_key = row.id.to_string();
        let existing = allocated_by_source.get(&source_key);
        let allocated_minor = existing
            .map(|allocation| minor_from_bd(&allocation.amount))
            .unwrap_or(0);
        let linked_payment_id = existing.map(|allocation| allocation.payment_id.to_string());
        if existing.is_some() {
            continue;
        }
        let mut credit = credit_from_row(row, allocated_minor, linked_payment_id);
        credit.branch_id = branch_id.to_string();
        row_by_credit.insert(credit.id.clone(), row);
        core_credits.push(credit);
    }
    let candidates = suggest_credits(&core_invoice, &core_credits, &core_payments);
    let credits_json: Vec<Value> = candidates
        .iter()
        .map(|candidate| {
            let revision = row_by_credit
                .get(&candidate.credit_id)
                .map(|row| credit_revision(row))
                .unwrap_or_default();
            json!({
                "credit_id": candidate.credit_id,
                "masked_account": candidate.masked_account,
                "booking_date": candidate.booking_date,
                "amount_minor": candidate.amount_minor,
                "amount": bd_from_minor(candidate.amount_minor).to_string(),
                "currency": candidate.currency,
                "safe_payer_reference": candidate.safe_payer_reference,
                "remaining_minor": candidate.remaining_minor,
                "remaining": bd_from_minor(candidate.remaining_minor).to_string(),
                "reasons": candidate.reasons.iter().map(|reason| reason.as_str()).collect::<Vec<_>>(),
                "suggested": candidate.suggested,
                "existing_payment_id": candidate.existing_payment_id,
                "revision": revision,
            })
        })
        .collect();

    let invoice_allocations = queries::load_allocations(&mut conn, branch_id, Some(invoice_id))?;
    let payment_by_id: HashMap<Uuid, &crate::api_models::BillingPayment> =
        payments.iter().map(|payment| (payment.id, payment)).collect();
    let mut allocations_json = Vec::new();
    for allocation in &invoice_allocations {
        let source_id = allocation
            .source_transaction_id
            .as_deref()
            .and_then(|value| Uuid::parse_str(value.trim()).ok());
        let masked_account = match source_id {
            Some(credit_id) => match queries::load_credit_row(&mut conn, branch_id, credit_id, false)? {
                Some(row) => mask_account(row.account_bank.as_deref(), row.account_number.as_deref()),
                None => "Masked account".to_string(),
            },
            None => "Masked account".to_string(),
        };
        let payment = payment_by_id.get(&allocation.payment_id);
        let effect = if allocation.old_amount_due == allocation.new_amount_due
            && allocation.old_amount_paid == allocation.new_amount_paid
        {
            "linked_existing_evidence"
        } else {
            "new_payment"
        };
        let erp_projection = crate::receipt_trace::projection_state_for_payment(
            &mut conn,
            branch_id,
            allocation.payment_id,
        )
        .unwrap_or_else(|error| {
            tracing::warn!("credit review ERP projection lookup failed: {error}");
            "unposted_unmapped".to_string()
        });
        allocations_json.push(json!({
            "id": allocation.id,
            "credit_id": source_id,
            "invoice_id": allocation.invoice_id,
            "payment_id": allocation.payment_id,
            "payment_number": payment.map(|value| value.payment_number.clone()),
            "payment_status": payment.map(|value| value.status.clone()),
            "amount_minor": minor_from_bd(&allocation.amount),
            "amount": allocation.amount.to_string(),
            "currency": allocation.currency,
            "status": allocation.status,
            "effect": effect,
            "erp_projection": erp_projection,
            "masked_source_account": masked_account,
            "reviewer": allocation.actor,
            "reason": allocation.reason,
            "decided_at": allocation.created_at,
            "before_due_minor": minor_from_bd(&allocation.old_amount_due),
            "after_due_minor": minor_from_bd(&allocation.new_amount_due),
            "before_paid_minor": minor_from_bd(&allocation.old_amount_paid),
            "after_paid_minor": minor_from_bd(&allocation.new_amount_paid),
        }));
    }
    let discrepancies = queries::load_discrepancies(&mut conn, branch_id, invoice_id)?;
    let discrepancies_json: Vec<Value> = discrepancies
        .iter()
        .map(|item| {
            json!({
                "id": item.id,
                "allocation_id": item.allocation_id,
                "credit_id": item.credit_id,
                "reason": item.reason,
                "original_amount_minor": minor_from_bd(&item.original_amount),
                "corrected_amount_minor": item.corrected_amount.as_ref().map(minor_from_bd),
                "corrected_status": item.corrected_status,
                "raised_at": item.raised_at,
                "resolved": item.resolved,
                "resolution": item.resolution,
                "resolved_by": item.resolved_by,
                "resolved_at": item.resolved_at,
            })
        })
        .collect();
    let reviews_json: Vec<Value> = reviews
        .iter()
        .map(|review| {
            json!({
                "id": review.id,
                "credit_id": review.credit_id,
                "action": review.action,
                "reviewer": review.reviewer,
                "reason": review.reason,
                "before_due_minor": minor_from_bd(&review.before_due),
                "after_due_minor": minor_from_bd(&review.after_due),
                "allocation_id": review.allocation_id,
                "payment_id": review.payment_id,
                "decided_at": review.created_at,
            })
        })
        .collect();
    Ok(Json(json!({
        "invoice": invoice,
        "invoice_id": invoice_id,
        "revision": invoice.updated_at.timestamp_millis().to_string(),
        "currency": invoice.currency,
        "credits": credits_json,
        "allocations": allocations_json,
        "discrepancies": discrepancies_json,
        "review_history": reviews_json,
        "reviewer": reviewer_from_headers(&headers),
        "max_allocate_minor": minor_from_bd(&invoice.amount_due),
        "erp_projection": "unposted_unmapped",
    })))
}

pub(crate) async fn preview_credit(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(invoice_id): Path<Uuid>,
    Json(req): Json<PreviewRequest>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let credit_id = parse_uuid(&req.credit_id, "credit_id")?;
    let mut conn = state
        .pool
        .get()
        .map_err(|error| err(StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {error}")))?;
    let branch_id = crate::scope::branch_from_jwt(&headers, &mut conn)
        .unwrap_or_else(|| crate::get_bot_context(&state.pool, &state.get_default_bot));
    let invoice = queries::load_invoice(&mut conn, branch_id, invoice_id, false)?;
    let row = queries::load_credit_row(&mut conn, branch_id, credit_id, false)?
        .ok_or_else(|| review_error(ReviewError::CreditNotFound))?;
    if !model::account_allowed(&row, branch_id) {
        return Err(review_error(ReviewError::CreditNotFound));
    }
    if !model::incoming_credit_allowed(&row) {
        return Err(review_error(ReviewError::CreditNotPosted));
    }
    let allocations = queries::load_allocations_for_source(&mut conn, branch_id, &credit_id.to_string())?;
    let payments = queries::load_payments(&mut conn, branch_id)?;
    let core_payments = existing_payments(&payments);
    let mut core_invoice = invoice_to_core(&invoice);
    core_invoice.revision = 1;
    let mut credit = credit_from_row(
        &row,
        allocations
            .first()
            .map(|allocation| minor_from_bd(&allocation.amount))
            .unwrap_or(0),
        allocations.first().map(|allocation| allocation.payment_id.to_string()),
    );
    credit.branch_id = branch_id.to_string();
    let amount_minor = req.amount_minor.unwrap_or(credit.amount_minor);
    let preview = preview_allocation(&core_invoice, &credit, amount_minor, &core_payments)
        .map_err(review_error)?;
    let before_paid_minor = minor_from_bd(&invoice.amount_paid);
    let mut payload = preview_json(&preview, before_paid_minor);
    if let Some(object) = payload.as_object_mut() {
        object.insert("credit_revision".to_string(), json!(credit_revision(&row)));
    }
    Ok(Json(payload))
}
