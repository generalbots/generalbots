//! JSON/response presentation and report loading for reconciliation.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::api::BillingApiState;

use super::actions::ActionPayload;
use super::ledger::{build_report, ReconciliationReport};
use super::model::{
    decimal_to_minor, minor_to_decimal, ReconError, ReconEvent, SellerCurrencySummary,
    SIGN_CONVENTION,
};
use super::records::{AuditRow, PostingRow};
use super::request::{connection, parse_period, query_scope, SummaryQuery};
use super::store::ensure_schema;

pub(crate) fn summary_json(summary: &SellerCurrencySummary) -> Value {
    json!({
        "org_id": summary.org_id,
        "branch_id": summary.branch_id,
        "currency": summary.currency,
        "opening_minor": summary.opening_minor,
        "opening": minor_to_decimal(summary.opening_minor),
        "invoiced_minor": summary.invoiced_minor,
        "invoiced": minor_to_decimal(summary.invoiced_minor),
        "credits_minor": summary.credits_minor,
        "credits": minor_to_decimal(summary.credits_minor),
        "payments_minor": summary.payments_minor,
        "payments": minor_to_decimal(summary.payments_minor),
        "returned_payments_minor": summary.returned_payments_minor,
        "returned_payments": minor_to_decimal(summary.returned_payments_minor),
        "closing_minor": summary.closing_minor,
        "closing": minor_to_decimal(summary.closing_minor),
        "expected_closing_minor": summary.expected_closing_minor(),
        "balanced": summary.balanced(),
        "sign_convention": SIGN_CONVENTION,
        "invoice_count": summary.invoice_count,
        "credit_count": summary.credit_count,
        "payment_count": summary.payment_count,
        "refund_count": summary.refund_count,
        "unmatched_event_count": summary.unmatched_event_count,
    })
}

pub(crate) fn report_json(report: &ReconciliationReport, include_entries: bool) -> Value {
    let currencies: Vec<Value> = report.currencies.iter().map(summary_json).collect();
    let has_data = !report.currencies.is_empty() || !report.entries.is_empty();
    let mut payload = json!({
        "read_only": true,
        "seller": {"org_id": report.org_id, "branch_id": report.branch_id},
        "period": {
            "from": report.from.map(|value| value.to_rfc3339()),
            "to": report.to.map(|value| value.to_rfc3339()),
            "to_exclusive": true,
        },
        "currency_filter": report.currency_filter,
        "currencies": currencies,
        "queue_counts": report.queue_counts,
        "state": if has_data { "ready" } else { "empty" },
        "empty": !has_data,
        "sign_convention": SIGN_CONVENTION,
        "generated_at": report.generated_at.to_rfc3339(),
    });
    if include_entries {
        let entries: Vec<Value> = report
            .entries
            .iter()
            .map(|entry| {
                let kind = match entry.kind {
                    super::model::SellerLedgerKind::Invoice => "invoice",
                    super::model::SellerLedgerKind::Credit => "credit",
                    super::model::SellerLedgerKind::Payment => "payment",
                    super::model::SellerLedgerKind::ReturnedPayment => "returned_payment",
                };
                json!({
                    "org_id": entry.org_id,
                    "branch_id": entry.branch_id,
                    "currency": entry.currency,
                    "kind": kind,
                    "amount_minor": entry.amount_minor,
                    "amount": minor_to_decimal(entry.amount_minor),
                    "matched": entry.matched,
                    "occurred_at": entry.occurred_at.to_rfc3339(),
                    "reference": entry.reference,
                })
            })
            .collect();
        if let Some(object) = payload.as_object_mut() {
            object.insert("entries".to_string(), Value::Array(entries));
        }
    }
    payload
}

pub(crate) fn audit_json(row: &AuditRow) -> Value {
    let details = serde_json::from_str::<Value>(&row.details)
        .unwrap_or_else(|_| Value::String(row.details.clone()));
    json!({
        "id": row.id,
        "action": row.action,
        "actor": row.actor,
        "reason": row.reason,
        "before_state": row.before_state,
        "after_state": row.after_state,
        "details": details,
        "idempotency_key": row.idempotency_key,
        "created_at": row.created_at.to_rfc3339(),
    })
}

pub(crate) fn posting_json(row: &PostingRow) -> Value {
    json!({
        "id": row.id,
        "event_id": row.event_id,
        "idempotency_key": row.idempotency_key,
        "effect_key": row.effect_key,
        "posting_kind": row.posting_kind,
        "amount_minor": decimal_to_minor(&row.amount),
        "amount": minor_to_decimal(decimal_to_minor(&row.amount)),
        "currency": row.currency,
        "invoice_id": row.invoice_id,
        "subscription_id": row.subscription_id,
        "actor": row.actor,
        "reason": row.reason,
        "created_at": row.created_at.to_rfc3339(),
    })
}

pub(crate) fn event_base_json(event: &ReconEvent) -> Value {
    json!({
        "id": event.id,
        "org_id": event.org_id,
        "branch_id": event.branch_id,
        "processor": event.processor,
        "environment": event.environment,
        "settlement_account": event.settlement_account,
        "event_id": event.event_id,
        "event_kind": event.event_kind,
        "external_invoice_id": event.external_invoice_id,
        "external_payment_id": event.external_payment_id,
        "external_refund_id": event.external_refund_id,
        "external_subscription_id": event.external_subscription_id,
        "external_customer_id": event.external_customer_id,
        "subscription_id": event.subscription_id,
        "amount_minor": event.amount_minor,
        "amount": minor_to_decimal(event.amount_minor),
        "currency": event.currency,
        "occurred_at": event.occurred_at.to_rfc3339(),
        "state": event.state,
        "reason_code": event.reason_code,
        "reason": event.reason,
        "correction": {
            "invoice_id": event.correction_invoice_id,
            "subscription_id": event.correction_subscription_id,
            "corrected_by": event.corrected_by,
            "corrected_at": event.corrected_at.map(|value| value.to_rfc3339()),
            "reason": event.correction_reason,
        },
        "test_mode": event.test_mode,
        "created_at": event.created_at.to_rfc3339(),
        "updated_at": event.updated_at.to_rfc3339(),
    })
}

pub(crate) fn action_json(payload: &ActionPayload) -> Value {
    json!({
        "outcome": payload.outcome,
        "event": event_base_json(&payload.event),
        "audit": payload.audit.iter().map(audit_json).collect::<Vec<_>>(),
        "postings": payload.postings.iter().map(posting_json).collect::<Vec<_>>(),
        "read_only_financial": false,
        "financial_mutation": "reconciliation_posting_only",
    })
}

pub(crate) fn run_report(
    state: &Arc<BillingApiState>,
    headers: &HeaderMap,
    query: &SummaryQuery,
) -> Result<(ReconciliationReport, Uuid, Uuid), (StatusCode, String)> {
    let mut conn = connection(state)?;
    let (org_id, branch_id) = query_scope(state, headers, &mut conn, query)?;
    let (from, to) = parse_period(query)?;
    ensure_schema(&mut conn)
        .map_err(ReconError::from)
        .map_err(ReconError::into_http)?;
    let report = build_report(
        &mut conn,
        org_id,
        branch_id,
        from,
        to,
        query.currency.as_deref(),
    )
    .map_err(ReconError::into_http)?;
    Ok((report, org_id, branch_id))
}

pub(crate) fn binary_response(content_type: &str, disposition: &str, bytes: Vec<u8>) -> Response {
    match Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CONTENT_DISPOSITION, disposition)
        .body(Body::from(bytes))
    {
        Ok(response) => response,
        Err(error) => {
            tracing::error!("billing reconciliation export response error: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "The reconciliation export could not be completed".to_string(),
            )
                .into_response()
        }
    }
}

