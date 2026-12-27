//! HTTP handlers for seller-scoped reconciliation (#4234).
//!
//! Reads are scoped to the caller's seller branch. Corrections and retries
//! require a billing role, a non-empty reason and append-only audit. The
//! offline event fixture endpoint only writes an inbox row, never money.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::Json;
use chrono::{DateTime, Utc};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::api::BillingApiState;

use super::actions::{retry_event, review_event, ReviewParams};
use super::export::{render_csv, render_ledger_pdf};
use super::model::{normalize_currency, ReconError};
use super::presenters::{
    action_json, audit_json, binary_response, event_base_json, posting_json, report_json,
    run_report,
};
use super::request::{
    connection, mutation_context, parse_optional_uuid, queue_query_as_summary, query_scope,
    IngestBody, QueueQuery, RetryBody, ReviewBody, SummaryQuery,
};
use super::store::{
    ensure_schema, ingest_event, list_events, load_audit, load_event, load_postings, NewEvent,
};

pub(crate) async fn get_summary(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<SummaryQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let (report, _, _) = run_report(&state, &headers, &query)?;
    Ok(Json(report_json(&report, false)))
}

pub(crate) async fn get_ledger(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<SummaryQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let (report, _, _) = run_report(&state, &headers, &query)?;
    Ok(Json(report_json(&report, true)))
}

pub(crate) async fn get_queue(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<QueueQuery>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = connection(&state)?;
    let scope = queue_query_as_summary(&query);
    let (org_id, branch_id) = query_scope(&state, &headers, &mut conn, &scope)?;
    ensure_schema(&mut conn)
        .map_err(ReconError::from)
        .map_err(ReconError::into_http)?;
    let currency = query
        .currency
        .as_deref()
        .map(normalize_currency)
        .filter(|value| !value.is_empty());
    let state_filter = query
        .state
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let limit = query.limit.unwrap_or(100).clamp(1, 500);
    let events = list_events(
        &mut conn,
        branch_id,
        state_filter,
        currency.as_deref(),
        limit,
    )
    .map_err(ReconError::into_http)?;
    let items: Vec<Value> = events.iter().map(event_base_json).collect();
    Ok(Json(json!({
        "read_only": true,
        "seller": {"org_id": org_id, "branch_id": branch_id},
        "count": items.len(),
        "events": items,
        "state": if items.is_empty() { "empty" } else { "ready" },
    })))
}

pub(crate) async fn get_event(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = connection(&state)?;
    let scope = SummaryQuery::default();
    let (_, branch_id) = query_scope(&state, &headers, &mut conn, &scope)?;
    ensure_schema(&mut conn)
        .map_err(ReconError::from)
        .map_err(ReconError::into_http)?;
    let event = load_event(&mut conn, branch_id, id)
        .map_err(ReconError::into_http)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, "reconciliation event not found".to_string()))?;
    let audit = load_audit(&mut conn, branch_id, id).map_err(ReconError::into_http)?;
    let postings = load_postings(&mut conn, branch_id, id).map_err(ReconError::into_http)?;
    Ok(Json(json!({
        "read_only": true,
        "event": event_base_json(&event),
        "audit": audit.iter().map(audit_json).collect::<Vec<_>>(),
        "postings": postings.iter().map(posting_json).collect::<Vec<_>>(),
    })))
}


pub(crate) async fn review(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<ReviewBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = connection(&state)?;
    let (_, branch_id, actor) = mutation_context(&state, &headers, &mut conn)?;
    let target_invoice_id = parse_optional_uuid(
        body.target_invoice_id.as_deref(),
        "target_invoice_id",
    )?;
    let target_subscription_id = parse_optional_uuid(
        body.target_subscription_id.as_deref(),
        "target_subscription_id",
    )?;
    let params = ReviewParams {
        branch_id,
        event_id: id,
        actor: &actor,
        action: &body.action,
        target_invoice_id,
        target_subscription_id,
        reason: &body.reason,
        idempotency_key: body.idempotency_key.as_deref(),
    };
    let payload = review_event(&mut conn, &params).map_err(ReconError::into_http)?;
    Ok(Json(action_json(&payload)))
}

pub(crate) async fn retry(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(body): Json<RetryBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = connection(&state)?;
    let (_, branch_id, actor) = mutation_context(&state, &headers, &mut conn)?;
    let payload = retry_event(
        &mut conn,
        branch_id,
        id,
        &actor,
        &body.reason,
        body.idempotency_key.as_deref(),
    )
    .map_err(ReconError::into_http)?;
    Ok(Json(action_json(&payload)))
}

pub(crate) async fn ingest(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Json(body): Json<IngestBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let mut conn = connection(&state)?;
    let (org_id, branch_id, actor) = mutation_context(&state, &headers, &mut conn)?;
    ensure_schema(&mut conn)
        .map_err(ReconError::from)
        .map_err(ReconError::into_http)?;
    let processor = body.processor.trim().to_ascii_lowercase();
    let environment = body.environment.trim().to_ascii_lowercase();
    let settlement_account = body.settlement_account.trim().to_ascii_lowercase();
    let event_id = body.event_id.trim().to_string();
    let event_kind = body.event_kind.trim().to_ascii_lowercase();
    if processor.is_empty()
        || environment.is_empty()
        || settlement_account.is_empty()
        || event_id.is_empty()
        || event_kind.is_empty()
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "processor, environment, settlement_account, event_id and event_kind are required"
                .to_string(),
        ));
    }
    let currency = normalize_currency(&body.currency);
    if currency.len() != 3 || !currency.chars().all(|character| character.is_ascii_alphabetic()) {
        return Err((
            StatusCode::BAD_REQUEST,
            "currency must be a 3-letter code".to_string(),
        ));
    }
    if body.amount_minor < 0 {
        return Err((
            StatusCode::BAD_REQUEST,
            "amount_minor must not be negative".to_string(),
        ));
    }
    let subscription_id =
        parse_optional_uuid(body.subscription_id.as_deref(), "subscription_id")?;
    let occurred_at = match body.occurred_at.as_deref().map(str::trim) {
        Some(text) if !text.is_empty() => DateTime::parse_from_rfc3339(text)
            .map(|value| value.with_timezone(&Utc))
            .map_err(|_| {
                (
                    StatusCode::BAD_REQUEST,
                    "occurred_at must be an RFC3339 timestamp".to_string(),
                )
            })?,
        _ => Utc::now(),
    };
    let reason = body
        .reason
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(500).collect::<String>())
        .unwrap_or_else(|| "Offline test-mode provider event recorded for review".to_string());
    let amount = crate::payment_posting::bd_from_minor(body.amount_minor);
    let input = NewEvent {
        org_id,
        branch_id,
        processor: &processor,
        environment: &environment,
        settlement_account: &settlement_account,
        event_id: &event_id,
        event_kind: &event_kind,
        external_invoice_id: body.external_invoice_id.as_deref(),
        external_payment_id: body.external_payment_id.as_deref(),
        external_refund_id: body.external_refund_id.as_deref(),
        external_subscription_id: body.external_subscription_id.as_deref(),
        external_customer_id: body.external_customer_id.as_deref(),
        subscription_id,
        amount,
        currency: &currency,
        occurred_at,
        reason: Some(&reason),
        test_mode: true,
    };
    let (event, created) = ingest_event(&mut conn, &input).map_err(ReconError::into_http)?;
    crate::reconciliation::store::insert_audit(
        &mut conn,
        branch_id,
        Some(event.id),
        None,
        "event.received",
        &actor,
        &reason,
        None,
        Some("needs_review"),
        &json!({
            "event_kind": event.event_kind,
            "processor": event.processor,
            "environment": event.environment,
            "settlement_account": event.settlement_account,
            "financial_effect": "none",
            "test_mode": true,
            "duplicate": !created,
        }),
        None,
    )
    .map_err(ReconError::into_http)?;
    Ok(Json(json!({
        "created": created,
        "duplicate": !created,
        "financial_effect": "none",
        "read_only_financial": true,
        "event": event_base_json(&event),
    })))
}

pub(crate) async fn export_csv(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<SummaryQuery>,
) -> Result<Response, (StatusCode, String)> {
    let (report, _, _) = run_report(&state, &headers, &query)?;
    let csv = render_csv(&report);
    Ok(binary_response(
        "text/csv; charset=utf-8",
        "attachment; filename=\"billing-reconciliation.csv\"",
        csv.into_bytes(),
    ))
}

pub(crate) async fn export_pdf(
    State(state): State<Arc<BillingApiState>>,
    headers: HeaderMap,
    Query(query): Query<SummaryQuery>,
) -> Result<Response, (StatusCode, String)> {
    let (report, _, _) = run_report(&state, &headers, &query)?;
    let pdf = render_ledger_pdf(&report);
    Ok(binary_response(
        "application/pdf",
        "attachment; filename=\"billing-reconciliation.pdf\"",
        pdf,
    ))
}
