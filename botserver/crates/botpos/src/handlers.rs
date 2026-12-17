use axum::extract::{Json, Path, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use diesel::RunQueryDsl;
use diesel::OptionalExtension;
use std::str::FromStr;

use crate::branch_scope::resolve_branch;
use crate::db;
use crate::storage::ensure_schema_sync;

const ORDER_COLUMNS: &str = "id, items, tax, total, status, payment_method, created_at, \
    client_reference, currency, contact_id, account_id, settlement_status, handoff_status, \
    handoff_pending_step, xrm_order_id, invoice_id, payment_id, payment_reference";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Product {
    pub id: Uuid,
    pub sku: String,
    pub name: String,
    pub price: String,
    pub stock: i64,
    pub category: String,
    pub active: bool,
    pub created_at: chrono::DateTime<Utc>,
    /// Stable link to the sellable Products item when this register row is
    /// mapped to managed inventory (#4439).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_id: Option<Uuid>,
    /// Distinguishes unavailable, out of stock, unlimited and available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub availability: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub available: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub unit_price: String,
}

fn default_currency() -> String {
    "USD".to_string()
}

fn default_settlement_status() -> String {
    "method_recorded".to_string()
}

fn default_handoff_status() -> String {
    "walk_in".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Order {
    pub id: Uuid,
    pub items: Vec<OrderItem>,
    pub tax: String,
    pub total: String,
    pub status: String,
    pub payment_method: String,
    pub created_at: chrono::DateTime<Utc>,
    /// Register recovery key. Present on orders created since #3528; older
    /// rows decode to `None` and keep the pre-recovery response shape.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_reference: Option<String>,
    #[serde(default = "default_currency")]
    pub currency: String,
    #[serde(default)]
    pub contact_id: Option<Uuid>,
    #[serde(default)]
    pub account_id: Option<Uuid>,
    #[serde(default = "default_settlement_status")]
    pub settlement_status: String,
    #[serde(default = "default_handoff_status")]
    pub handoff_status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handoff_pending_step: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub xrm_order_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invoice_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payment_reference: Option<String>,
    #[serde(default)]
    pub lifecycle_limitations: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct NewProduct {
    pub sku: String,
    pub name: String,
    pub price: String,
    pub stock: i64,
    pub category: String,
    /// Optional explicit mapping to a sellable Products item in the same
    /// branch. Without it, an exact SKU match inside the branch is stored.
    #[serde(default, alias = "products_item_id", alias = "linked_product_id")]
    pub product_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct NewOrder {
    pub items: Vec<OrderItem>,
    pub payment_method: String,
    /// Tax calculated by the register for this sale. The order routes used to
    /// drop it, so the stored total never matched the receipt the customer saw
    /// and a retry could not recognise the sale it had already recorded.
    #[serde(default)]
    pub tax: Option<f64>,
    /// Recovery key minted by the register for this cart. Reusing it on a retry
    /// returns the order already recorded instead of inserting a duplicate.
    #[serde(default)]
    pub client_reference: Option<String>,
    /// Total the register displayed. When present it is checked against the
    /// authoritative computation so a stale cart cannot charge a revised amount.
    #[serde(default)]
    pub total: Option<f64>,
    /// Existing branch-scoped customer/account selection (#4440). Absent means
    /// an anonymous walk-in: no customer is guessed or created.
    #[serde(default, alias = "customer_id")]
    pub contact_id: Option<Uuid>,
    #[serde(default)]
    pub account_id: Option<Uuid>,
    /// Register currency; normalized and validated before the sale is stored.
    #[serde(default)]
    pub currency: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct OrderQuery {
    /// Filters the list to the sale a recovering register is looking for.
    pub client_reference: Option<String>,
}

pub(crate) fn parse_decimal(s: &str) -> Result<Decimal, (StatusCode, String)> {
    s.parse::<Decimal>().map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid decimal '{s}': {e}")))
}

/// Sums `quantity * unit_price` for an order. The unit price is the same
/// decimal parser used by the product routes, so a malformed price fails the
/// whole order with a 400 instead of being skipped (a silently smaller total
/// is a money bug, not a tolerance).
pub(crate) fn order_total(items: &[OrderItem]) -> Result<Decimal, (StatusCode, String)> {
    let mut total = Decimal::ZERO;
    for item in items {
        let unit = parse_decimal(&item.unit_price)?;
        total += unit * Decimal::from(item.quantity);
    }
    Ok(total)
}

/// Validates the register's tax amount and turns it into the exact decimal the
/// `total` column stores. A missing tax keeps the older pre-tax behaviour; a
/// negative or non-finite value is a client bug, not a discount.
pub(crate) fn order_tax(tax: Option<f64>) -> Result<Decimal, (StatusCode, String)> {
    match tax {
        None => Ok(Decimal::ZERO),
        Some(value) if !value.is_finite() || value < 0.0 => Err((
            StatusCode::BAD_REQUEST,
            format!("Invalid tax '{value}': must be a non-negative number"),
        )),
        Some(value) => Decimal::from_str(&value.to_string()).map_err(|error| {
            (
                StatusCode::BAD_REQUEST,
                format!("Invalid tax '{value}': {error}"),
            )
        }),
    }
}

/// Trims the register's recovery key. An empty key is treated as absent so an
/// older client keeps posting orders without creating a unique row for `''`.
pub(crate) fn normalize_reference(reference: Option<String>) -> Result<Option<String>, (StatusCode, String)> {
    let raw = match reference {
        Some(raw) => raw,
        None => return Ok(None),
    };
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

/// One `pos_orders` row. The column order matches every SELECT below.
#[derive(diesel::QueryableByName)]
struct OrderRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    items: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    tax: Decimal,
    #[diesel(sql_type = diesel::sql_types::Numeric)]
    total: Decimal,
    #[diesel(sql_type = diesel::sql_types::Text)]
    status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    payment_method: String,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    created_at: chrono::DateTime<Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    client_reference: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    currency: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    contact_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    account_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Text)]
    settlement_status: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    handoff_status: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    handoff_pending_step: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    xrm_order_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    invoice_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    payment_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    payment_reference: Option<String>,
}

fn order_from_row(row: OrderRow) -> Order {
    Order {
        id: row.id,
        items: items_from_json(&row.items),
        tax: row.tax.to_string(),
        total: row.total.to_string(),
        status: row.status,
        payment_method: row.payment_method,
        created_at: row.created_at,
        client_reference: row.client_reference,
        currency: row.currency,
        contact_id: row.contact_id,
        account_id: row.account_id,
        settlement_status: row.settlement_status,
        handoff_status: row.handoff_status,
        handoff_pending_step: row.handoff_pending_step,
        xrm_order_id: row.xrm_order_id,
        invoice_id: row.invoice_id,
        payment_id: row.payment_id,
        payment_reference: row.payment_reference,
        lifecycle_limitations: crate::handoff::LIFECYCLE_LIMITATIONS
            .iter()
            .map(|value| (*value).to_string())
            .collect(),
    }
}

/// Looks up the order a recovering register already recorded. The `branch_id`
/// filter keeps a reference from one tenant out of another tenant's response.
fn find_order_by_reference(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    reference: &str,
) -> Result<Option<Order>, (StatusCode, String)> {
    let row: Option<OrderRow> = diesel::sql_query(format!(
        "SELECT {ORDER_COLUMNS} FROM pos_orders WHERE branch_id = $1 AND client_reference = $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(reference)
    .get_result(conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    Ok(row.map(order_from_row))
}

pub(crate) fn normalized_items(
    items: &[OrderItem],
) -> Result<Vec<(Uuid, i64, Decimal)>, (StatusCode, String)> {
    let mut aggregated: std::collections::BTreeMap<Uuid, (i64, Decimal)> =
        std::collections::BTreeMap::new();
    for item in items {
        let price = parse_decimal(&item.unit_price)?;
        match aggregated.get_mut(&item.product_id) {
            Some((quantity, existing_price)) => {
                if *existing_price != price {
                    return Err((
                        StatusCode::CONFLICT,
                        "Conflicting prices for the same item".to_string(),
                    ));
                }
                *quantity = quantity.checked_add(item.quantity).ok_or_else(|| {
                    (StatusCode::BAD_REQUEST, "Quantity overflow".to_string())
                })?;
            }
            None => {
                aggregated.insert(item.product_id, (item.quantity, price));
            }
        }
    }
    Ok(aggregated
        .into_iter()
        .map(|(product_id, (quantity, price))| (product_id, quantity, price))
        .collect())
}

fn stored_decimal(value: &str, label: &str) -> Result<Decimal, (StatusCode, String)> {
    Decimal::from_str(value).map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Stored order {label} is invalid: {error}"),
        )
    })
}

/// Accepts an idempotent retry only when every part of the purchase snapshot
/// matches the recorded sale. A reused key with different lines, quantities,
/// prices, payment method, tax or total is refused instead of replaying the
/// wrong receipt.
pub(crate) fn existing_order_with_snapshot(
    conn: &mut diesel::PgConnection,
    branch: Uuid,
    reference: &str,
    items: &[OrderItem],
    tax: Decimal,
    total: Decimal,
    payment_method: &str,
) -> Result<Option<Order>, (StatusCode, String)> {
    let existing = match find_order_by_reference(conn, branch, reference)? {
        Some(order) => order,
        None => return Ok(None),
    };
    let stored_total = stored_decimal(&existing.total, "total")?;
    let stored_tax = stored_decimal(&existing.tax, "tax")?;
    let requested_items = normalized_items(items)?;
    let stored_items = normalized_items(&existing.items)?;
    let same = stored_total == total
        && stored_tax == tax
        && existing.payment_method == payment_method
        && stored_items == requested_items;
    if !same {
        return Err((
            StatusCode::CONFLICT,
            "client_reference already used for a different order".to_string(),
        ));
    }
    Ok(Some(existing))
}

/// Decodes the `items` JSONB column into order lines. Rows written by an older
/// schema may miss a field: a line without a usable `product_id` is dropped
/// (it cannot be joined back to a product) while a missing quantity or price
/// falls back to the zero value the column itself uses.
pub(crate) fn items_from_json(value: &serde_json::Value) -> Vec<OrderItem> {
    value
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(OrderItem {
                        product_id: row
                            .get("product_id")
                            .and_then(|p| p.as_str())
                            .and_then(|s| Uuid::parse_str(s).ok())?,
                        quantity: row.get("quantity").and_then(|q| q.as_i64()).unwrap_or(0),
                        unit_price: row
                            .get("unit_price")
                            .and_then(|p| p.as_str())
                            .unwrap_or("0")
                            .to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_else(Vec::new)
}

pub async fn list_products(headers: HeaderMap) -> Result<Json<Vec<Product>>, (StatusCode, String)> {
    crate::catalog::list_products(headers).await
}

pub async fn create_product(
    headers: HeaderMap,
    Json(req): Json<NewProduct>,
) -> Result<Json<Product>, (StatusCode, String)> {
    crate::catalog::create_product(headers, Json(req)).await
}

pub async fn list_orders(headers: HeaderMap, Query(query): Query<OrderQuery>) -> Result<Json<Vec<Order>>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let reference = normalize_reference(query.client_reference)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let rows: Vec<OrderRow> = match reference.as_deref() {
        Some(reference) => diesel::sql_query(format!(
            "SELECT {ORDER_COLUMNS} FROM pos_orders
             WHERE branch_id = $1 AND client_reference = $2
             ORDER BY created_at DESC LIMIT 500"
        ))
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Text, _>(reference)
        .load(&mut conn)
        .map_err(db::map_diesel_err)?,
        None => diesel::sql_query(format!(
            "SELECT {ORDER_COLUMNS} FROM pos_orders
             WHERE branch_id = $1 ORDER BY created_at DESC LIMIT 500"
        ))
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .load(&mut conn)
        .map_err(db::map_diesel_err)?,
    };
    Ok(Json(rows.into_iter().map(order_from_row).collect()))
}

pub async fn create_order(
    headers: HeaderMap,
    Json(req): Json<NewOrder>,
) -> Result<Json<Order>, axum::response::Response> {
    crate::handoff::create_order(headers, req).await
}

pub async fn get_order(headers: HeaderMap, Path(id): Path<String>) -> Result<Json<Order>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id '{id}': {e}")))?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let row: Option<OrderRow> = diesel::sql_query(format!(
        "SELECT {ORDER_COLUMNS} FROM pos_orders WHERE id = $1 AND branch_id = $2"
    ))
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .get_result(&mut conn)
    .optional()
    .map_err(db::map_diesel_err)?;
    let r = row.ok_or((StatusCode::NOT_FOUND, format!("Order {id} not found")))?;
    Ok(Json(order_from_row(r)))
}
#[cfg(test)]
#[path = "parse_decimal_tests.rs"]
mod parse_decimal_tests;

#[cfg(test)]
#[path = "handlers_tests.rs"]
mod handlers_tests;
