//! #4438/#4440 — explicit POS settlement, return, reversal, shift-close and
//! fiscal trace boundary.
//!
//! A POS sale records the payment method and stores one `billing_payments` row
//! with status `recorded`; it never claims that money settled. The lifecycle
//! trace reads the real invoice/payment/banking state instead of inventing a
//! posted credit. Returns, reversals and shift close are recorded locally in
//! branch-scoped tables with explicit boundaries: Billing credit notes,
//! settlement allocation, bank posting and fiscal documents remain outside the
//! register and require the existing Billing/Tax review flows.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Jsonb, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use diesel::OptionalExtension;
use rust_decimal::Decimal;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::str::FromStr;
use uuid::Uuid;

use crate::branch_scope::resolve_branch;
use crate::db;
use crate::handoff::error_response;
use crate::handoff_store::load_stored;
use crate::product_map::relation_exists;
use crate::storage::ensure_schema_sync;

pub(crate) const SETTLEMENT_BOUNDARY: &str = "method_recorded_not_settled";
pub(crate) const BANKING_BOUNDARY: &str = "not_posted_billing_review_required";
pub(crate) const FISCAL_BOUNDARY: &str = "not_integrated_no_fiscal_document";
pub(crate) const RETURN_BOUNDARY: &str = "local_only_not_posted_to_billing";
pub(crate) const REVERSAL_BANK_BOUNDARY: &str = "bank_not_posted";
pub(crate) const SHIFT_BOUNDARY: &str = "summary_only_no_bank_or_fiscal_posting";

#[derive(Debug, Deserialize)]
pub struct ReturnItemRequest {
    pub product_id: Uuid,
    pub quantity: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateReturnRequest {
    #[serde(default)]
    pub items: Vec<ReturnItemRequest>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub client_reference: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateReversalRequest {
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub client_reference: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CloseShiftRequest {
    #[serde(default)]
    pub counted_cash: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub client_reference: Option<String>,
}

#[derive(diesel::QueryableByName)]
struct ReturnRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    client_reference: Option<String>,
    #[diesel(sql_type = Text)]
    reason: String,
    #[diesel(sql_type = Jsonb)]
    items: Value,
    #[diesel(sql_type = Numeric)]
    total: Decimal,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    settlement_boundary: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct ReversalRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    client_reference: Option<String>,
    #[diesel(sql_type = Text)]
    reason: String,
    #[diesel(sql_type = Numeric)]
    amount: Decimal,
    #[diesel(sql_type = Text)]
    payment_method: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    settlement_boundary: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct InvoiceTraceRow {
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Numeric)]
    total: Decimal,
    #[diesel(sql_type = Numeric)]
    amount_paid: Decimal,
    #[diesel(sql_type = Numeric)]
    amount_due: Decimal,
    #[diesel(sql_type = Text)]
    currency: String,
}

#[derive(diesel::QueryableByName)]
struct PaymentTraceRow {
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Numeric)]
    amount: Decimal,
    #[diesel(sql_type = Text)]
    currency: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    refunded_at: Option<DateTime<Utc>>,
}

#[derive(diesel::QueryableByName)]
struct ShiftOrderRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Text)]
    payment_method: String,
    #[diesel(sql_type = Numeric)]
    total: Decimal,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

#[derive(diesel::QueryableByName)]
struct ShiftRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    client_reference: Option<String>,
    #[diesel(sql_type = Timestamptz)]
    opened_at: DateTime<Utc>,
    #[diesel(sql_type = Timestamptz)]
    closed_at: DateTime<Utc>,
    #[diesel(sql_type = Numeric)]
    opening_amount: Decimal,
    #[diesel(sql_type = Nullable<Numeric>)]
    counted_cash: Option<Decimal>,
    #[diesel(sql_type = Jsonb)]
    totals: Value,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    settlement_boundary: String,
}

#[derive(diesel::QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    n: i64,
}

#[derive(diesel::QueryableByName)]
struct ShiftIdRow {
    #[diesel(sql_type = Nullable<SqlUuid>)]
    shift_id: Option<Uuid>,
}

fn clean_text(raw: Option<&str>, fallback: &str, max: usize) -> Result<String, (StatusCode, String)> {
    let text = raw.map(str::trim).unwrap_or("");
    if text.chars().any(char::is_control) {
        return Err((StatusCode::BAD_REQUEST, "Text must be printable".to_string()));
    }
    if text.chars().count() > max {
        return Err((StatusCode::BAD_REQUEST, format!("Text must be at most {max} characters")));
    }
    Ok(if text.is_empty() { fallback.to_string() } else { text.to_string() })
}

fn clean_reference(raw: Option<&str>) -> Result<Option<String>, (StatusCode, String)> {
    let Some(raw) = raw else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > 128 || trimmed.chars().any(char::is_control) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Invalid client_reference: 1-128 printable characters".to_string(),
        ));
    }
    Ok(Some(trimmed.to_string()))
}

fn money(value: Decimal) -> String {
    let mut amount = value;
    amount.rescale(2);
    amount.to_string()
}

fn return_json(row: &ReturnRow, order_id: Uuid) -> Value {
    json!({
        "id": row.id,
        "order_id": order_id,
        "status": row.status,
        "reason": row.reason,
        "items": row.items,
        "total": money(row.total),
        "client_reference": row.client_reference,
        "created_at": row.created_at,
        "settlement_boundary": row.settlement_boundary,
        "boundaries": {
            "billing_credit_note": "not_posted",
            "payment_refund": "not_posted",
            "bank": "not_posted",
            "fiscal": FISCAL_BOUNDARY,
            "inventory": "not_adjusted_by_pos_lifecycle"
        }
    })
}

fn reversal_json(row: &ReversalRow, order_id: Uuid) -> Value {
    json!({
        "id": row.id,
        "order_id": order_id,
        "status": row.status,
        "reason": row.reason,
        "amount": money(row.amount),
        "payment_method": row.payment_method,
        "client_reference": row.client_reference,
        "created_at": row.created_at,
        "settlement_boundary": row.settlement_boundary,
        "boundaries": {
            "invoice_amount_paid": "unchanged",
            "billing_payment": "unchanged_recorded_not_settled",
            "bank": REVERSAL_BANK_BOUNDARY,
            "fiscal": FISCAL_BOUNDARY
        }
    })
}

fn shift_json(row: &ShiftRow) -> Value {
    json!({
        "id": row.id,
        "status": row.status,
        "client_reference": row.client_reference,
        "opened_at": row.opened_at,
        "closed_at": row.closed_at,
        "opening_amount": money(row.opening_amount),
        "counted_cash": row.counted_cash.map(money),
        "totals": row.totals,
        "settlement_boundary": row.settlement_boundary,
        "boundaries": {
            "banking_deposit": "not_posted",
            "fiscal_receipt": "not_posted",
            "settlement": SETTLEMENT_BOUNDARY
        }
    })
}

fn load_returns(conn: &mut PgConnection, branch: Uuid, order_id: Uuid) -> Result<Vec<ReturnRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, client_reference, reason, items, total, status, settlement_boundary, created_at \
         FROM pos_order_returns WHERE branch_id = $1 AND order_id = $2 \
         ORDER BY created_at ASC, id ASC",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(order_id)
    .load(conn)
}

fn load_reversal(
    conn: &mut PgConnection,
    branch: Uuid,
    order_id: Uuid,
) -> Result<Option<ReversalRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, client_reference, reason, amount, payment_method, status, \
                settlement_boundary, created_at \
         FROM pos_order_reversals WHERE branch_id = $1 AND order_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(order_id)
    .get_result(conn)
    .optional()
}

fn load_shift_by_reference(
    conn: &mut PgConnection,
    branch: Uuid,
    reference: &str,
) -> Result<Option<ShiftRow>, diesel::result::Error> {
    diesel::sql_query(
        "SELECT id, client_reference, opened_at, closed_at, opening_amount, counted_cash, \
                totals, status, settlement_boundary \
         FROM pos_shifts WHERE branch_id = $1 AND client_reference = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(reference)
    .get_result(conn)
    .optional()
}

fn load_invoice_trace(
    conn: &mut PgConnection,
    branch: Uuid,
    invoice_id: Uuid,
) -> Result<Option<InvoiceTraceRow>, diesel::result::Error> {
    if !relation_exists(conn, "billing_invoices")? {
        return Ok(None);
    }
    diesel::sql_query(
        "SELECT status, total, amount_paid, amount_due, currency \
         FROM billing_invoices WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(invoice_id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()
}

fn load_payment_trace(
    conn: &mut PgConnection,
    branch: Uuid,
    payment_id: Uuid,
) -> Result<Option<PaymentTraceRow>, diesel::result::Error> {
    if !relation_exists(conn, "billing_payments")? {
        return Ok(None);
    }
    diesel::sql_query(
        "SELECT status, amount, currency, refunded_at \
         FROM billing_payments WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(payment_id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()
}

fn order_shift_id(
    conn: &mut PgConnection,
    branch: Uuid,
    order_id: Uuid,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let row: Option<ShiftIdRow> = diesel::sql_query(
        "SELECT shift_id FROM pos_orders WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(order_id)
    .bind::<SqlUuid, _>(branch)
    .get_result(conn)
    .optional()?;
    Ok(row.and_then(|item| item.shift_id))
}

fn require_branch(headers: &HeaderMap) -> Result<Uuid, Response> {
    resolve_branch(headers).map_err(|(status, message)| {
        error_response(status, "pos-auth-required", message)
    })
}

fn require_conn() -> Result<diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<PgConnection>>, Response> {
    let pool = db::pool().map_err(|(status, message)| {
        error_response(status, "pos-storage-unavailable", message)
    })?;
    pool.get().map_err(|error| {
        log::warn!("botpos pool error: {error}");
        error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "pos-storage-unavailable",
            "The register storage is unavailable.",
        )
    })
}

fn parse_order_id(id: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(id.trim()).map_err(|_| {
        error_response(
            StatusCode::BAD_REQUEST,
            "pos-invalid-order",
            format!("Invalid order id '{id}'"),
        )
    })
}

pub async fn create_return(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<CreateReturnRequest>,
) -> Result<Json<Value>, Response> {
    ensure_schema_sync().map_err(|(status, message)| {
        error_response(status, "pos-storage-unavailable", message)
    })?;
    let branch = require_branch(&headers)?;
    let order_id = parse_order_id(&id)?;
    if req.items.is_empty() {
        return Err(error_response(
            StatusCode::BAD_REQUEST,
            "pos-empty-return",
            "A return needs at least one item.",
        ));
    }
    let reason = clean_text(req.reason.as_deref(), "POS return", 500)
        .map_err(|(status, message)| error_response(status, "pos-invalid-return", message))?;
    let reference = clean_reference(req.client_reference.as_deref())
        .map_err(|(status, message)| error_response(status, "pos-invalid-return", message))?;
    let mut conn = require_conn()?;
    let order = load_stored(&mut conn, branch, order_id, false)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?
        .ok_or_else(|| {
            error_response(StatusCode::NOT_FOUND, "pos-order-not-found", format!("Order {order_id} not found"))
        })?;
    if order.status == "reversed" {
        return Err(error_response(
            StatusCode::CONFLICT,
            "pos-return-reversed",
            "A reversed sale cannot be returned.",
        ));
    }
    if let Some(reference) = reference.as_deref() {
        #[derive(diesel::QueryableByName)]
        struct ExistingRow {
            #[diesel(sql_type = Text)]
            order_id: String,
        }
        let existing: Option<ExistingRow> = diesel::sql_query(
            "SELECT order_id::text AS order_id FROM pos_order_returns \
             WHERE branch_id = $1 AND client_reference = $2 LIMIT 1",
        )
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(reference)
        .get_result(&mut conn)
        .optional()
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
        if let Some(existing) = existing {
            if existing.order_id != order_id.to_string() {
                return Err(error_response(
                    StatusCode::CONFLICT,
                    "pos-return-reference-conflict",
                    "client_reference was already used for a different order.",
                ));
            }
            let rows = load_returns(&mut conn, branch, order_id)
                .map_err(db::map_diesel_err)
                .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
            if let Some(row) = rows.iter().find(|row| row.client_reference.as_deref() == Some(reference)) {
                return Ok(Json(return_json(row, order_id)));
            }
        }
    }

    // Validate requested quantities against the sale and prior recorded returns.
    let mut requested: BTreeMap<Uuid, i64> = BTreeMap::new();
    for item in &req.items {
        if item.quantity <= 0 {
            return Err(error_response(
                StatusCode::BAD_REQUEST,
                "pos-invalid-quantity",
                "Return quantities must be whole positive numbers.",
            ));
        }
        let next = requested
            .get(&item.product_id)
            .copied()
            .unwrap_or(0)
            .checked_add(item.quantity)
            .ok_or_else(|| {
                error_response(
                    StatusCode::BAD_REQUEST,
                    "pos-invalid-quantity",
                    "Return quantity is too large.",
                )
            })?;
        requested.insert(item.product_id, next);
    }
    let mut sold: BTreeMap<Uuid, i64> = BTreeMap::new();
    let mut prices: BTreeMap<Uuid, Decimal> = BTreeMap::new();
    for line in &order.items {
        let entry = sold.entry(line.product_id).or_insert(0);
        *entry = entry.saturating_add(line.quantity.max(0));
        prices.entry(line.product_id).or_insert_with(|| {
            Decimal::from_str(&line.unit_price).unwrap_or(Decimal::ZERO)
        });
    }
    let existing_returns = load_returns(&mut conn, branch, order_id)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let mut returned: BTreeMap<Uuid, i64> = BTreeMap::new();
    for row in &existing_returns {
        if let Some(items) = row.items.as_array() {
            for item in items {
                let Some(product_id) = item.get("product_id").and_then(Value::as_str).and_then(|raw| Uuid::parse_str(raw).ok()) else { continue; };
                let qty = item.get("quantity").and_then(Value::as_i64).unwrap_or(0);
                if qty > 0 {
                    *returned.entry(product_id).or_insert(0) += qty;
                }
            }
        }
    }
    let mut total = Decimal::ZERO;
    let mut response_items: Vec<Value> = Vec::new();
    let mut total_returned_after = 0_i64;
    let total_sold: i64 = sold.values().sum();
    for (product_id, qty) in &requested {
        let available = sold.get(product_id).copied().unwrap_or(0);
        if available <= 0 {
            return Err(error_response(
                StatusCode::CONFLICT,
                "pos-return-item-not-sold",
                "The returned item is not part of this sale.",
            ));
        }
        let already = returned.get(product_id).copied().unwrap_or(0);
        if already + qty > available {
            return Err(error_response(
                StatusCode::CONFLICT,
                "pos-return-exceeds-sold",
                "The return quantity exceeds the remaining sold quantity.",
            ));
        }
        let price = prices.get(product_id).copied().unwrap_or(Decimal::ZERO);
        total += price * Decimal::from(*qty);
        total_returned_after += already + qty;
        response_items.push(json!({
            "product_id": product_id,
            "quantity": qty,
            "unit_price": money(price),
            "amount": money(price * Decimal::from(*qty)),
        }));
    }
    let new_status = if total_returned_after >= total_sold && total_sold > 0 {
        "returned"
    } else {
        "partially_returned"
    };
    let return_id = Uuid::new_v4();
    let now = Utc::now();
    let stored_items = Value::Array(response_items);
    conn.transaction::<(), diesel::result::Error, _>(|tx| {
        diesel::sql_query(
            "INSERT INTO pos_order_returns \
             (id, branch_id, order_id, client_reference, reason, items, total, status, \
              settlement_boundary, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'recorded', $8, $9)",
        )
        .bind::<SqlUuid, _>(return_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(order_id)
        .bind::<Nullable<Text>, _>(reference.as_deref())
        .bind::<Text, _>(&reason)
        .bind::<Jsonb, _>(&stored_items)
        .bind::<Numeric, _>(total)
        .bind::<Text, _>(RETURN_BOUNDARY)
        .bind::<Timestamptz, _>(now)
        .execute(tx)?;
        diesel::sql_query(
            "UPDATE pos_orders SET status = $3 WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(order_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(new_status)
        .execute(tx)?;
        Ok(())
    })
    .map_err(db::map_diesel_err)
    .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let rows = load_returns(&mut conn, branch, order_id)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let row = rows
        .into_iter()
        .find(|row| row.id == return_id)
        .ok_or_else(|| {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "pos-storage-unavailable", "Return was not stored.")
        })?;
    Ok(Json(return_json(&row, order_id)))
}

pub async fn create_reversal(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<CreateReversalRequest>,
) -> Result<Json<Value>, Response> {
    ensure_schema_sync().map_err(|(status, message)| {
        error_response(status, "pos-storage-unavailable", message)
    })?;
    let branch = require_branch(&headers)?;
    let order_id = parse_order_id(&id)?;
    let reason = clean_text(req.reason.as_deref(), "POS payment reversal", 500)
        .map_err(|(status, message)| error_response(status, "pos-invalid-reversal", message))?;
    let reference = clean_reference(req.client_reference.as_deref())
        .map_err(|(status, message)| error_response(status, "pos-invalid-reversal", message))?;
    let mut conn = require_conn()?;
    let order = load_stored(&mut conn, branch, order_id, false)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?
        .ok_or_else(|| {
            error_response(StatusCode::NOT_FOUND, "pos-order-not-found", format!("Order {order_id} not found"))
        })?;
    if order.status == "reversed" {
        if let Some(existing) = load_reversal(&mut conn, branch, order_id)
            .map_err(db::map_diesel_err)
            .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))? {
            return Ok(Json(reversal_json(&existing, order_id)));
        }
    }
    if order.status == "returned" {
        return Err(error_response(
            StatusCode::CONFLICT,
            "pos-reversal-returned",
            "A fully returned sale cannot be reversed.",
        ));
    }
    if let Some(reference) = reference.as_deref() {
        #[derive(diesel::QueryableByName)]
        struct ExistingRow {
            #[diesel(sql_type = Text)]
            order_id: String,
        }
        let existing: Option<ExistingRow> = diesel::sql_query(
            "SELECT order_id::text AS order_id FROM pos_order_reversals \
             WHERE branch_id = $1 AND client_reference = $2 LIMIT 1",
        )
        .bind::<SqlUuid, _>(branch)
        .bind::<Text, _>(reference)
        .get_result(&mut conn)
        .optional()
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
        if let Some(existing) = existing {
            if existing.order_id != order_id.to_string() {
                return Err(error_response(
                    StatusCode::CONFLICT,
                    "pos-reversal-reference-conflict",
                    "client_reference was already used for a different order.",
                ));
            }
            if let Some(row) = load_reversal(&mut conn, branch, order_id)
                .map_err(db::map_diesel_err)
                .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))? {
                return Ok(Json(reversal_json(&row, order_id)));
            }
        }
    }
    if let Some(existing) = load_reversal(&mut conn, branch, order_id)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))? {
        return Ok(Json(reversal_json(&existing, order_id)));
    }
    let is_cash = order.payment_method.eq_ignore_ascii_case("cash");
    let status = if is_cash { "recorded" } else { "pending_settlement" };
    let boundary = if is_cash {
        "cash_reversal_recorded_no_bank_posting"
    } else {
        "provider_not_connected_bank_not_posted"
    };
    let reversal_id = Uuid::new_v4();
    let now = Utc::now();
    conn.transaction::<(), diesel::result::Error, _>(|tx| {
        diesel::sql_query(
            "INSERT INTO pos_order_reversals \
             (id, branch_id, order_id, client_reference, reason, amount, payment_method, \
              status, settlement_boundary, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind::<SqlUuid, _>(reversal_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<SqlUuid, _>(order_id)
        .bind::<Nullable<Text>, _>(reference.as_deref())
        .bind::<Text, _>(&reason)
        .bind::<Numeric, _>(order.total)
        .bind::<Text, _>(&order.payment_method)
        .bind::<Text, _>(status)
        .bind::<Text, _>(boundary)
        .bind::<Timestamptz, _>(now)
        .execute(tx)?;
        diesel::sql_query(
            "UPDATE pos_orders SET status = 'reversed' WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(order_id)
        .bind::<SqlUuid, _>(branch)
        .execute(tx)?;
        Ok(())
    })
    .map_err(db::map_diesel_err)
    .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let row = load_reversal(&mut conn, branch, order_id)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?
        .ok_or_else(|| {
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "pos-storage-unavailable", "Reversal was not stored.")
        })?;
    Ok(Json(reversal_json(&row, order_id)))
}

pub async fn close_shift(
    headers: HeaderMap,
    Json(req): Json<CloseShiftRequest>,
) -> Result<Json<Value>, Response> {
    ensure_schema_sync().map_err(|(status, message)| {
        error_response(status, "pos-storage-unavailable", message)
    })?;
    let branch = require_branch(&headers)?;
    let reference = clean_reference(req.client_reference.as_deref())
        .map_err(|(status, message)| error_response(status, "pos-invalid-shift", message))?;
    let counted_cash = match req.counted_cash.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => {
            let value = Decimal::from_str(raw).map_err(|_| {
                error_response(StatusCode::BAD_REQUEST, "pos-invalid-shift", "counted_cash must be a decimal amount.")
            })?;
            if value < Decimal::ZERO {
                return Err(error_response(
                    StatusCode::BAD_REQUEST,
                    "pos-invalid-shift",
                    "counted_cash cannot be negative.",
                ));
            }
            Some(value)
        }
        None => None,
    };
    let _reason = clean_text(req.reason.as_deref(), "POS shift close", 500)
        .map_err(|(status, message)| error_response(status, "pos-invalid-shift", message))?;
    let mut conn = require_conn()?;
    if let Some(reference) = reference.as_deref() {
        if let Some(existing) = load_shift_by_reference(&mut conn, branch, reference)
            .map_err(db::map_diesel_err)
            .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))? {
            return Ok(Json(shift_json(&existing)));
        }
    }
    let orders: Vec<ShiftOrderRow> = diesel::sql_query(
        "SELECT id, payment_method, total, status, created_at FROM pos_orders \
         WHERE branch_id = $1 \
           AND created_at > COALESCE((SELECT MAX(closed_at) FROM pos_shifts WHERE branch_id = $1), '-infinity'::timestamptz) \
         ORDER BY created_at ASC, id ASC",
    )
    .bind::<SqlUuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)
    .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let mut counts: BTreeMap<String, i64> = BTreeMap::new();
    let mut totals: BTreeMap<String, Decimal> = BTreeMap::new();
    let mut order_ids: Vec<Uuid> = Vec::new();
    let mut gross = Decimal::ZERO;
    let mut net = Decimal::ZERO;
    let mut returned_count = 0_i64;
    let mut reversed_count = 0_i64;
    for row in &orders {
        order_ids.push(row.id);
        counts.insert("orders".to_string(), counts.get("orders").copied().unwrap_or(0) + 1);
        match row.status.as_str() {
            "returned" | "partially_returned" => {
                returned_count += 1;
            }
            "reversed" => {
                reversed_count += 1;
            }
            _ => {}
        }
        gross += row.total;
        if row.status == "completed" {
            net += row.total;
            *totals.entry(row.payment_method.clone()).or_insert(Decimal::ZERO) += row.total;
            *counts.entry(row.payment_method.clone()).or_insert(0) += 1;
        }
    }
    counts.insert("returned".to_string(), returned_count);
    counts.insert("reversed".to_string(), reversed_count);
    let totals_json = json!({
        "orders": counts.get("orders").copied().unwrap_or(order_ids.len() as i64),
        "returned": returned_count,
        "reversed": reversed_count,
        "gross_total": money(gross),
        "net_unreversed_completed": money(net),
        "by_method": totals.iter().map(|(method, amount)| {
            (method.clone(), json!({
                "count": counts.get(method).copied().unwrap_or(0),
                "amount": money(*amount)
            }))
        }).collect::<serde_json::Map<String, Value>>(),
        "order_ids": order_ids.iter().map(Uuid::to_string).collect::<Vec<_>>()
    });
    let now = Utc::now();
    let opened_at = orders.first().map(|row| row.created_at).unwrap_or(now);
    let shift_id = Uuid::new_v4();
    conn.transaction::<(), diesel::result::Error, _>(|tx| {
        diesel::sql_query(
            "INSERT INTO pos_shifts \
             (id, branch_id, client_reference, opened_at, closed_at, opening_amount, \
              counted_cash, totals, status, settlement_boundary, created_at) \
             VALUES ($1, $2, $3, $4, $5, 0, $6, $7, 'closed', $8, $9)",
        )
        .bind::<SqlUuid, _>(shift_id)
        .bind::<SqlUuid, _>(branch)
        .bind::<Nullable<Text>, _>(reference.as_deref())
        .bind::<Timestamptz, _>(opened_at)
        .bind::<Timestamptz, _>(now)
        .bind::<Nullable<Numeric>, _>(counted_cash)
        .bind::<Jsonb, _>(&totals_json)
        .bind::<Text, _>(SHIFT_BOUNDARY)
        .bind::<Timestamptz, _>(now)
        .execute(tx)?;
        for order_id in &order_ids {
            diesel::sql_query(
                "UPDATE pos_orders SET shift_id = $3 WHERE id = $1 AND branch_id = $2",
            )
            .bind::<SqlUuid, _>(*order_id)
            .bind::<SqlUuid, _>(branch)
            .bind::<SqlUuid, _>(shift_id)
            .execute(tx)?;
        }
        Ok(())
    })
    .map_err(db::map_diesel_err)
    .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let row: Option<ShiftRow> = diesel::sql_query(
        "SELECT id, client_reference, opened_at, closed_at, opening_amount, counted_cash, \
                totals, status, settlement_boundary \
         FROM pos_shifts WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(shift_id)
    .bind::<SqlUuid, _>(branch)
    .get_result(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)
    .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let row = row.ok_or_else(|| {
        error_response(StatusCode::INTERNAL_SERVER_ERROR, "pos-storage-unavailable", "Shift was not stored.")
    })?;
    Ok(Json(shift_json(&row)))
}

pub async fn lifecycle_trace(
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, Response> {
    ensure_schema_sync().map_err(|(status, message)| {
        error_response(status, "pos-storage-unavailable", message)
    })?;
    let branch = require_branch(&headers)?;
    let order_id = parse_order_id(&id)?;
    let mut conn = require_conn()?;
    let order = load_stored(&mut conn, branch, order_id, false)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?
        .ok_or_else(|| {
            error_response(StatusCode::NOT_FOUND, "pos-order-not-found", format!("Order {order_id} not found"))
        })?;
    let invoice = match order.invoice_id {
        Some(invoice_id) => load_invoice_trace(&mut conn, branch, invoice_id)
            .map_err(db::map_diesel_err)
            .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?,
        None => None,
    };
    let payment = match order.payment_id {
        Some(payment_id) => load_payment_trace(&mut conn, branch, payment_id)
            .map_err(db::map_diesel_err)
            .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?,
        None => None,
    };
    let returns = load_returns(&mut conn, branch, order_id)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let reversal = load_reversal(&mut conn, branch, order_id)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let shift_id = order_shift_id(&mut conn, branch, order_id)
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
    let mut banking_count = 0_i64;
    if relation_exists(&mut conn, "banking_transactions")
        .map_err(db::map_diesel_err)
        .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?
    {
        if let Some(reference) = order.payment_reference.as_deref() {
            let row: CountRow = diesel::sql_query(
                "SELECT COUNT(*) AS n FROM banking_transactions \
                 WHERE branch_id = $1 AND (source_reference = $2 OR external_reference = $2)",
            )
            .bind::<SqlUuid, _>(branch)
            .bind::<Text, _>(reference)
            .get_result(&mut conn)
            .map_err(db::map_diesel_err)
            .map_err(|(status, message)| error_response(status, "pos-storage-unavailable", message))?;
            banking_count = row.n;
        }
    }
    let returns_json: Vec<Value> = returns.iter().map(|row| return_json(row, order_id)).collect();
    let reversal_json_value = reversal.as_ref().map(|row| reversal_json(row, order_id));
    let amount_paid = invoice.as_ref().map(|row| money(row.amount_paid));
    let amount_due = invoice.as_ref().map(|row| money(row.amount_due));
    let invoice_total = invoice.as_ref().map(|row| money(row.total));
    let payment_status = payment.as_ref().map(|row| row.status.clone());
    let trace = json!({
        "order_id": order.id,
        "branch_scoped": true,
        "status": order.status,
        "settlement_status": order.settlement_status,
        "settlement_confirmed": false,
        "handoff_status": order.handoff_status,
        "handoff_pending_step": order.handoff_pending_step,
        "xrm_order_id": order.xrm_order_id,
        "invoice_id": order.invoice_id,
        "payment_id": order.payment_id,
        "payment_reference": order.payment_reference,
        "shift_id": shift_id,
        "steps": [
            {
                "step": "sale",
                "status": order.status,
                "total": money(order.total),
                "tax": money(order.tax),
                "currency": order.currency,
                "created_at": order.created_at
            },
            {
                "step": "customer",
                "status": if order.contact_id.is_some() || order.account_id.is_some() { "linked" } else { "walk_in" },
                "contact_id": order.contact_id,
                "account_id": order.account_id
            },
            {
                "step": "handoff",
                "status": order.handoff_status,
                "pending_step": order.handoff_pending_step,
                "xrm_order_id": order.xrm_order_id,
                "invoice_id": order.invoice_id,
                "payment_id": order.payment_id
            },
            {
                "step": "settlement",
                "status": order.settlement_status,
                "confirmed": false,
                "boundary": SETTLEMENT_BOUNDARY,
                "detail": "The register records the payment method; Billing allocation and bank settlement require explicit review."
            },
            {
                "step": "receipt",
                "status": payment.as_ref().map(|row| row.status.clone()).unwrap_or_else(|| "none".to_string()),
                "payment_id": order.payment_id,
                "amount": payment.as_ref().map(|row| money(row.amount)),
                "currency": payment.as_ref().map(|row| row.currency.clone()),
                "method": order.payment_method,
                "reference": order.payment_reference,
                "refunded_at": payment.as_ref().and_then(|row| row.refunded_at)
            },
            {
                "step": "invoice",
                "status": invoice.as_ref().map(|row| row.status.clone()).unwrap_or_else(|| "none".to_string()),
                "invoice_id": order.invoice_id,
                "total": invoice_total,
                "amount_paid": amount_paid,
                "amount_due": amount_due,
                "currency": invoice.as_ref().map(|row| row.currency.clone()),
                "boundary_hint": "A recorded POS receipt leaves amount_paid unchanged until Billing posts an allocation."
            },
            {
                "step": "banking",
                "status": if banking_count > 0 { "matched_reference_found" } else { "not_posted" },
                "matched_transactions": banking_count,
                "boundary": BANKING_BOUNDARY,
                "detail": "Bank credits are matched explicitly during Billing credit review; POS never posts a credit."
            },
            {
                "step": "fiscal",
                "status": "not_integrated",
                "boundary": FISCAL_BOUNDARY,
                "detail": "No fiscal document is issued by this POS sale path."
            },
            {
                "step": "returns",
                "status": if returns.is_empty() { "none" } else { "recorded" },
                "count": returns.len(),
                "items": returns_json,
                "boundary": RETURN_BOUNDARY
            },
            {
                "step": "reversals",
                "status": reversal.as_ref().map(|row| row.status.clone()).unwrap_or_else(|| "none".to_string()),
                "reversal": reversal_json_value,
                "boundary": REVERSAL_BANK_BOUNDARY
            },
            {
                "step": "shift_close",
                "status": if shift_id.is_some() { "closed" } else { "open_or_not_closed" },
                "shift_id": shift_id,
                "boundary": SHIFT_BOUNDARY
            }
        ],
        "financial": {
            "invoice_present": invoice.is_some(),
            "invoice_status": invoice.as_ref().map(|row| row.status.clone()),
            "invoice_total": invoice_total,
            "amount_paid": amount_paid,
            "amount_due": amount_due,
            "payment_status": payment_status,
            "banking_matched_transactions": banking_count
        },
        "boundaries": {
            "settlement": SETTLEMENT_BOUNDARY,
            "banking_credit": BANKING_BOUNDARY,
            "fiscal": FISCAL_BOUNDARY,
            "returns": RETURN_BOUNDARY,
            "reversals": REVERSAL_BANK_BOUNDARY,
            "shift_close": SHIFT_BOUNDARY
        }
    });
    Ok(Json(trace))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_labels_are_stable_and_never_claim_posting() {
        for boundary in [
            SETTLEMENT_BOUNDARY,
            BANKING_BOUNDARY,
            FISCAL_BOUNDARY,
            RETURN_BOUNDARY,
            REVERSAL_BANK_BOUNDARY,
            SHIFT_BOUNDARY,
        ] {
            assert!(!boundary.contains("posted"));
            assert!(!boundary.contains("settled"));
            assert!(!boundary.contains("paid"));
        }
        assert_eq!(SETTLEMENT_BOUNDARY, "method_recorded_not_settled");
        assert_eq!(FISCAL_BOUNDARY, "not_integrated_no_fiscal_document");
    }

    #[test]
    fn clean_text_and_reference_validate_bounds() {
        assert_eq!(clean_text(None, "POS return", 500), Ok("POS return".to_string()));
        assert_eq!(clean_text(Some("  refund "), "POS return", 500), Ok("refund".to_string()));
        assert!(clean_text(Some("bad\nline"), "POS return", 500).is_err());
        assert_eq!(clean_reference(Some("  ref-1 ")), Ok(Some("ref-1".to_string())));
        assert!(clean_reference(Some("bad\u{0}ref")).is_err());
    }

    #[test]
    fn money_rescales_to_two_places() {
        assert_eq!(money(Decimal::new(1250, 2)), "12.50");
        assert_eq!(money(Decimal::new(12, 0)), "12.00");
    }
}
