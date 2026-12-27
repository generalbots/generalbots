//! Retail product price list handlers.

use axum::extract::{Json, Query};
use axum::http::{HeaderMap, StatusCode};
use chrono::NaiveDate;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::db;
use crate::edits::parse_optional_store;
use crate::mutations::resolve_workspace;
use crate::validation;

fn bad_request(message: impl Into<String>) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message.into())
}

fn clean_sku(raw: &str) -> Result<String, (StatusCode, String)> {
    validation::clean_required(raw, "SKU", 80).map_err(bad_request)
}

#[derive(Debug, Deserialize)]
pub(crate) struct PriceQuery {
    #[serde(default)]
    branch_id: Option<String>,
    #[serde(default)]
    sku: Option<String>,
    #[serde(default)]
    tier: Option<String>,
}

/// Request body for creating a product price.
#[derive(Debug, Deserialize)]
pub struct PricePayload {
    #[serde(default)]
    branch_id: Option<String>,
    #[serde(default)]
    sku: String,
    #[serde(default)]
    product: Option<String>,
    #[serde(default)]
    tier: String,
    #[serde(default)]
    price: String,
    #[serde(default)]
    min_qty: Option<i32>,
    #[serde(default)]
    currency: Option<String>,
    #[serde(default)]
    effective_from: Option<NaiveDate>,
    #[serde(default)]
    effective_until: Option<NaiveDate>,
}

/// Lists product prices for the caller's workspace.
pub async fn list_prices(
    headers: HeaderMap,
    Query(query): Query<PriceQuery>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = match query.branch_id.as_deref() {
        Some(raw) if !raw.trim().is_empty() && !raw.eq_ignore_ascii_case("all") => {
            Some(parse_optional_store(&mut conn, workspace, Some(raw))?.unwrap_or(workspace))
        }
        _ => None,
    };
    let tier = match query.tier.as_deref().map(str::trim).filter(|value| !value.is_empty()) {
        Some(raw) => Some(validation::validate_tier(raw).map_err(bad_request)?),
        None => None,
    };
    let sku = query.sku.as_deref().map(str::trim).filter(|value| !value.is_empty());
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] store_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] branch_name: String,
        #[diesel(sql_type = diesel::sql_types::Text)] sku: String,
        #[diesel(sql_type = diesel::sql_types::Text)] product: String,
        #[diesel(sql_type = diesel::sql_types::Text)] tier: String,
        #[diesel(sql_type = diesel::sql_types::Numeric)] price: rust_decimal::Decimal,
        #[diesel(sql_type = diesel::sql_types::Integer)] min_qty: i32,
        #[diesel(sql_type = diesel::sql_types::Text)] currency: String,
        #[diesel(sql_type = diesel::sql_types::Date)] effective_from: NaiveDate,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Date>)] effective_until: Option<NaiveDate>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT p.id, p.store_id, coalesce(b.name, '') AS branch_name, p.sku, p.product,
                p.tier, p.price, p.min_qty, p.currency, p.effective_from, p.effective_until
         FROM retail_product_prices p
         LEFT JOIN retail_branches b ON b.id = p.store_id AND b.branch_id = p.branch_id
         WHERE p.branch_id = $1
           AND ($2::uuid IS NULL OR p.store_id = $2)
           AND ($3::text IS NULL OR p.sku = $3)
           AND ($4::text IS NULL OR p.tier = $4)
         ORDER BY p.sku ASC, p.tier ASC, p.min_qty ASC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(store)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(sku)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(tier.as_deref())
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "store_id": r.store_id, "branch_id": r.store_id,
        "branch_name": r.branch_name, "sku": r.sku, "product": r.product,
        "tier": r.tier, "price": r.price.to_string(), "min_qty": r.min_qty,
        "currency": r.currency, "effective_from": r.effective_from.to_string(),
        "effective_until": r.effective_until.map(|date| date.to_string()),
    })).collect();
    Ok(axum::Json(serde_json::json!({ "items": items })))
}

/// Creates a product price entry for the caller's workspace.
pub async fn create_price(
    headers: HeaderMap,
    Json(req): Json<PricePayload>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    db::ensure_schema_sync()?;
    let workspace = resolve_workspace(&headers)?;
    let sku = clean_sku(&req.sku)?;
    let product = req
        .product
        .as_deref()
        .map(|value| validation::clean_trimmed(value, 160))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| sku.clone());
    let tier = validation::validate_tier(&req.tier).map_err(bad_request)?;
    let price = validation::parse_decimal(&req.price, "price").map_err(bad_request)?;
    if price < rust_decimal::Decimal::ZERO {
        return Err(bad_request("Price cannot be negative"));
    }
    let min_qty = req.min_qty.unwrap_or(1);
    if !(1..=1_000_000).contains(&min_qty) {
        return Err(bad_request("Minimum quantity must be between 1 and 1000000"));
    }
    if let (Some(from), Some(until)) = (req.effective_from, req.effective_until) {
        if until < from {
            return Err(bad_request("Effective until cannot be before effective from"));
        }
    }
    let currency = req
        .currency
        .as_deref()
        .map(|value| validation::clean_trimmed(value, 8).to_ascii_uppercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "BRL".to_string());
    let effective_from = req.effective_from;
    let effective_until = req.effective_until;
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let store = parse_optional_store(&mut conn, workspace, req.branch_id.as_deref())?
        .unwrap_or(workspace);
    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO retail_product_prices
            (id, branch_id, store_id, sku, product, tier, price, min_qty, currency, effective_from, effective_until)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, COALESCE($10, CURRENT_DATE), $11)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(workspace)
    .bind::<diesel::sql_types::Uuid, _>(store)
    .bind::<diesel::sql_types::Text, _>(&sku)
    .bind::<diesel::sql_types::Text, _>(&product)
    .bind::<diesel::sql_types::Text, _>(&tier)
    .bind::<diesel::sql_types::Numeric, _>(price)
    .bind::<diesel::sql_types::Integer, _>(min_qty)
    .bind::<diesel::sql_types::Text, _>(&currency)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(effective_from)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Date>, _>(effective_until)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({
        "id": id, "store_id": store, "sku": sku, "product": product, "tier": tier,
        "price": price.to_string(), "min_qty": min_qty, "currency": currency,
        "effective_from": effective_from, "effective_until": effective_until,
    })))
}
