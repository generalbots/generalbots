//! #4440 — POS sale handoff to the existing XRM order and Billing contracts.
//!
//! A named sale (an existing branch-scoped `contact_id` or `account_id`) is
//! linked to one `sales_orders` row, one `billing_invoices` row with the POS
//! lines, one `sales_billing_links` row so XRM approval reuses the invoice, and
//! one `billing_payments` receipt with its stable reference. A walk-in keeps
//! every customer/XRM/invoice/payment id null and is never invoiced. Repeating
//! the same `client_reference` returns the same linked rows; a failed handoff
//! leaves the POS order pending with the exact downstream step.
//!
//! The receipt records the payment method (`cash`, `card`, `pix`) and stays
//! `recorded`; it never claims a confirmed settlement or changes the invoice
//! balance. Bank credits are reconciled against the receipt by the billing
//! review flow, never by creating a second sale.
//!
//! Lifecycle boundaries: returns, payment reversals and cashier shift close are
//! recorded locally by `lifecycle.rs` with explicit boundaries; they never post
//! a Billing credit note, bank settlement or fiscal document.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

use crate::branch_scope::resolve_branch;
use crate::db;
use crate::handlers::{NewOrder, Order};
use crate::handoff_link::complete_handoff;
use crate::handoff_store::{build_intent, intent_from_stored, load_stored};
use crate::storage::ensure_schema_sync;

pub(crate) const LIFECYCLE_LIMITATIONS: [&str; 3] = ["returns", "reversals", "shift_close"];

#[derive(Debug, Clone)]
pub(crate) struct HandoffIntent {
    pub(crate) contact_id: Option<Uuid>,
    pub(crate) account_id: Option<Uuid>,
    pub(crate) currency: String,
    pub(crate) payment_method: String,
    pub(crate) customer_name: String,
    pub(crate) customer_email: Option<String>,
}

pub(crate) fn normalize_currency(raw: Option<String>) -> Result<String, (StatusCode, String)> {
    let candidate = raw.unwrap_or_default().trim().to_ascii_uppercase();
    if candidate.is_empty() {
        return Ok("USD".to_string());
    }
    if candidate.len() == 3 && candidate.chars().all(|c| c.is_ascii_uppercase()) {
        return Ok(candidate);
    }
    Err((
        StatusCode::BAD_REQUEST,
        "currency must be a three-letter ISO code".to_string(),
    ))
}

/// Validates and normalizes the checkout body before the order is committed.
pub(crate) fn prepare_request(
    conn: &mut PgConnection,
    branch: Uuid,
    req: &mut NewOrder,
) -> Result<HandoffIntent, (StatusCode, String)> {
    let currency = normalize_currency(req.currency.take())?;
    req.currency = Some(currency.clone());
    let method = req.payment_method.trim().to_string();
    if method.is_empty() || method.len() > 50 || method.chars().any(char::is_control) {
        return Err((
            StatusCode::BAD_REQUEST,
            "payment_method must be 1-50 printable characters".to_string(),
        ));
    }
    req.payment_method = method.clone();
    build_intent(
        conn,
        branch,
        req.contact_id,
        req.account_id,
        currency,
        method,
    )
}

pub(crate) fn existing_matches_intent(
    order: &Order,
    intent: &HandoffIntent,
) -> Result<(), (StatusCode, String)> {
    let same = order.contact_id == intent.contact_id
        && order.account_id == intent.account_id
        && order.currency.eq_ignore_ascii_case(&intent.currency)
        && order.payment_method == intent.payment_method;
    if same {
        return Ok(());
    }
    Err((
        StatusCode::CONFLICT,
        "client_reference already used for a different order".to_string(),
    ))
}

/// Runs the idempotent handoff for a committed POS order.
pub(crate) fn ensure_order_links(
    conn: &mut PgConnection,
    branch: Uuid,
    order_id: Uuid,
    supplied: Option<&HandoffIntent>,
) -> Result<Order, (StatusCode, String)> {
    let existing = load_stored(conn, branch, order_id, false)
        .map_err(db::map_diesel_err)?
        .ok_or((StatusCode::NOT_FOUND, format!("Order {order_id} not found")))?;
    let intent = match supplied {
        Some(intent) => {
            if existing.contact_id != intent.contact_id
                || existing.account_id != intent.account_id
                || !existing.currency.eq_ignore_ascii_case(&intent.currency)
                || existing.payment_method != intent.payment_method
            {
                return Err((
                    StatusCode::CONFLICT,
                    "client_reference already used for a different order".to_string(),
                ));
            }
            intent.clone()
        }
        None => intent_from_stored(conn, branch, &existing)?,
    };
    complete_handoff(conn, branch, order_id, &intent)
}

pub(crate) fn error_response(
    status: StatusCode,
    code: &'static str,
    message: impl Into<String>,
) -> Response {
    let message = message.into();
    (
        status,
        Json(json!({ "code": code, "message": message, "error": message })),
    )
        .into_response()
}

pub async fn retry_handoff(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Order>, Response> {
    ensure_schema_sync()
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let branch = resolve_branch(&headers)
        .map_err(|(status, message)| error_response(status, "pos-auth-required", message))?;
    let parsed = Uuid::parse_str(id.trim()).map_err(|_| {
        error_response(
            StatusCode::BAD_REQUEST,
            "pos-invalid-order",
            format!("Invalid order id '{id}'"),
        )
    })?;
    let pool = db::pool()
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let mut conn = pool.get().map_err(|error| {
        log::warn!("botpos pool error: {error}");
        error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "pos-storage-unavailable",
            "The register storage is unavailable.",
        )
    })?;
    let order = ensure_order_links(&mut conn, branch, parsed, None)
        .map_err(|(status, message)| error_response(status, "pos-handoff-failed", message))?;
    Ok(Json(order))
}

/// Validates the named customer/account before checkout and completes the
/// downstream handoff after the POS order commits (#4440).
pub(crate) async fn create_order(
    headers: HeaderMap,
    mut req: NewOrder,
) -> Result<Json<Order>, Response> {
    ensure_schema_sync()
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let branch = resolve_branch(&headers)
        .map_err(|(status, message)| error_response(status, "pos-auth-required", message))?;
    let intent = {
        let pool = db::pool()
            .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
        let mut conn = pool.get().map_err(|error| {
            log::warn!("botpos pool error: {error}");
            error_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "pos-storage-unavailable",
                "The register storage is unavailable.",
            )
        })?;
        prepare_request(&mut conn, branch, &mut req)
            .map_err(|(status, message)| error_response(status, "pos-customer-invalid", message))?
    };
    let Json(saved) = crate::checkout::create_order(headers, req)
        .await
        .map_err(|error| error.into_response())?;
    existing_matches_intent(&saved, &intent)
        .map_err(|(status, message)| error_response(status, "pos-reference-conflict", message))?;
    let pool = db::pool()
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let mut conn = pool.get().map_err(|error| {
        log::warn!("botpos pool error: {error}");
        error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "pos-storage-unavailable",
            "The register storage is unavailable.",
        )
    })?;
    let updated = ensure_order_links(&mut conn, branch, saved.id, Some(&intent))
        .map_err(|(status, message)| error_response(status, "pos-handoff-failed", message))?;
    Ok(Json(updated))
}
