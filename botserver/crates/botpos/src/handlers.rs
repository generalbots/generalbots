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

const ORDER_COLUMNS: &str = "id, items, tax, total, status, payment_method, created_at, client_reference";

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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderItem {
    pub product_id: Uuid,
    pub quantity: i64,
    pub unit_price: String,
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
}

#[derive(Debug, Deserialize)]
pub struct NewProduct {
    pub sku: String,
    pub name: String,
    pub price: String,
    pub stock: i64,
    pub category: String,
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
}

#[derive(Debug, Default, Deserialize)]
pub struct OrderQuery {
    /// Filters the list to the sale a recovering register is looking for.
    pub client_reference: Option<String>,
}

fn parse_decimal(s: &str) -> Result<Decimal, (StatusCode, String)> {
    s.parse::<Decimal>().map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid decimal '{s}': {e}")))
}

/// Sums `quantity * unit_price` for an order. The unit price is the same
/// decimal parser used by the product routes, so a malformed price fails the
/// whole order with a 400 instead of being skipped (a silently smaller total
/// is a money bug, not a tolerance).
fn order_total(items: &[OrderItem]) -> Result<Decimal, (StatusCode, String)> {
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
fn order_tax(tax: Option<f64>) -> Result<Decimal, (StatusCode, String)> {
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
fn normalize_reference(reference: Option<String>) -> Result<Option<String>, (StatusCode, String)> {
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

fn normalized_items(
    items: &[OrderItem],
) -> Result<Vec<(Uuid, i64, Decimal)>, (StatusCode, String)> {
    let mut normalized = Vec::with_capacity(items.len());
    for item in items {
        let price = parse_decimal(&item.unit_price)?;
        normalized.push((item.product_id, item.quantity, price));
    }
    normalized.sort_by(|left, right| {
        left.0
            .cmp(&right.0)
            .then(left.1.cmp(&right.1))
            .then(left.2.cmp(&right.2))
    });
    Ok(normalized)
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
fn existing_order_with_snapshot(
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
fn items_from_json(value: &serde_json::Value) -> Vec<OrderItem> {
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
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] sku: String,
        #[diesel(sql_type = diesel::sql_types::Text)] name: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)] price: Decimal,
        #[diesel(sql_type = diesel::sql_types::BigInt)] stock: i64,
        #[diesel(sql_type = diesel::sql_types::Text)] category: String,
        #[diesel(sql_type = diesel::sql_types::Bool)] active: bool,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, sku, name, price, stock, category, active, created_at
         FROM pos_products WHERE branch_id = $1 ORDER BY name ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(rows.into_iter().map(|r| Product {
        id: r.id, sku: r.sku, name: r.name, price: r.price.to_string(),
        stock: r.stock, category: r.category, active: r.active, created_at: r.created_at,
    }).collect()))
}

pub async fn create_product(headers: HeaderMap, Json(req): Json<NewProduct>) -> Result<Json<Product>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let price = parse_decimal(&req.price)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let now = Utc::now();
    diesel::sql_query(
        "INSERT INTO pos_products (id, sku, name, price, stock, category, active, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, true, $7, $8)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&req.sku)
    .bind::<diesel::sql_types::Text, _>(&req.name)
    .bind::<diesel::sql_types::Numeric, _>(price)
    .bind::<diesel::sql_types::BigInt, _>(req.stock)
    .bind::<diesel::sql_types::Text, _>(&req.category)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(Product {
        id, sku: req.sku, name: req.name, price: price.to_string(),
        stock: req.stock, category: req.category, active: true, created_at: now,
    }))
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

pub async fn create_order(headers: HeaderMap, Json(req): Json<NewOrder>) -> Result<Json<Order>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let subtotal = order_total(&req.items)?;
    let tax = order_tax(req.tax)?;
    let total = subtotal + tax;
    let reference = normalize_reference(req.client_reference)?;
    // #3528 — a retry after a lost response must return the sale already
    // recorded, not insert a second one. The unique index covers the race
    // between this lookup and the insert.
    if let Some(reference) = reference.as_deref() {
        if let Some(existing) = existing_order_with_snapshot(
            &mut conn,
            branch,
            reference,
            &req.items,
            tax,
            total,
            &req.payment_method,
        )? {
            return Ok(Json(existing));
        }
    }
    let id = Uuid::new_v4();
    let now = Utc::now();
    let items_json = serde_json::to_value(&req.items).map_err(|e| {
        (StatusCode::INTERNAL_SERVER_ERROR, format!("Serialize: {e}"))
    })?;
    let inserted = diesel::sql_query(
        "INSERT INTO pos_orders (id, items, tax, total, status, payment_method, created_at, branch_id, client_reference)
         VALUES ($1, $2, $3, $4, 'created', $5, $6, $7, $8)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Jsonb, _>(&items_json)
    .bind::<diesel::sql_types::Numeric, _>(tax)
    .bind::<diesel::sql_types::Numeric, _>(total)
    .bind::<diesel::sql_types::Text, _>(&req.payment_method)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(reference.as_deref())
    .execute(&mut conn);
    if let Err(error) = inserted {
        if let Some(reference) = reference.as_deref() {
            if let Some(existing) = existing_order_with_snapshot(
                &mut conn,
                branch,
                reference,
                &req.items,
                tax,
                total,
                &req.payment_method,
            )? {
                return Ok(Json(existing));
            }
        }
        return Err(db::map_diesel_err(error));
    }
    Ok(Json(Order {
        id, items: req.items, tax: tax.to_string(), total: total.to_string(), status: "created".to_string(),
        payment_method: req.payment_method, created_at: now, client_reference: reference,
    }))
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
