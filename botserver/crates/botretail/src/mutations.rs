//! HTTP handlers for creating/updating retail branches, promotions and
//! suppliers, plus the stock/top-products reads the Retail app makes on open.

use axum::extract::Query;
use axum::http::{HeaderMap, StatusCode};
use botcore::shared::tenant;
use diesel::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::db;

pub(crate) fn resolve_branch(headers: &HeaderMap) -> Uuid {
    if tenant::user_id_from_claims(headers).is_some() {
        return tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil);
    }
    if tenant::org_from_request(headers).is_none() {
        return Uuid::nil();
    }
    let Ok(pool) = crate::db::pool() else {
        return Uuid::nil();
    };
    let Ok(mut conn) = pool.get() else {
        return Uuid::nil();
    };
    tenant::branch_from_request(headers, &mut conn).unwrap_or_else(Uuid::nil)
}

// Branch/promotion/supplier mutations live in `edits.rs`; re-export the
// handlers so the mounted router keeps its `mutations::*` paths.
pub use crate::edits::{
    create_branch, create_promotion, create_supplier, list_branches, list_promotions,
    list_suppliers, update_branch,
};


// ---------------------------------------------------------------------------
// Stock & top products (#2955)
// ---------------------------------------------------------------------------

/// Query shared by the branch-scoped stock and ranking reads.
#[derive(Debug, Default, Deserialize)]
pub struct RetailReadQuery {
    /// Requested branch, checked against the authenticated branch.
    #[serde(default)]
    pub branch_id: Option<String>,
    /// Reporting period for the product ranking.
    #[serde(default)]
    pub period: Option<String>,
}

pub(crate) fn verified_workspace(scope: Option<Uuid>) -> Result<Uuid, (StatusCode, String)> {
    scope.ok_or_else(|| (StatusCode::UNAUTHORIZED, "Missing workspace scope".to_string()))
}

fn read_branch(
    scope: Option<Uuid>,
    query: &RetailReadQuery,
) -> Result<(Uuid, Uuid), (StatusCode, String)> {
    let claim = verified_workspace(scope)?;
    let requested = query
        .branch_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && !value.eq_ignore_ascii_case("all"));
    match requested {
        None => Ok((claim, claim)),
        Some(raw) => {
            let parsed = Uuid::parse_str(raw).map_err(|_| {
                (StatusCode::BAD_REQUEST, format!("Invalid branch_id '{raw}'"))
            })?;
            Ok((claim, parsed))
        }
    }
}

async fn relation_exists(conn: &mut diesel::PgConnection, name: &str) -> bool {
    #[derive(diesel::QueryableByName)]
    struct ExistsRow {
        #[diesel(sql_type = diesel::sql_types::Bool)]
        present: bool,
    }
    diesel::sql_query("SELECT to_regclass($1) IS NOT NULL AS present")
        .bind::<diesel::sql_types::Text, _>(name)
        .get_result::<ExistsRow>(conn)
        .map(|row| row.present)
        .unwrap_or(false)
}

/// The picker sends retail_branches.id. Only stores returned by the caller's
/// branch list are selectable. A verified global claim is a scope, not a wildcard.
async fn authorize_store(
    conn: &mut diesel::PgConnection,
    claim: Uuid,
    branch: Uuid,
) -> Result<String, (StatusCode, String)> {
    if claim == branch && !relation_exists(conn, "retail_branches").await {
        return Ok(String::new());
    }
    #[derive(diesel::QueryableByName)]
    struct BranchNameRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
    }
    let store = diesel::sql_query("SELECT name FROM retail_branches WHERE id = $1 AND branch_id = $2")
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(claim)
        .get_result::<BranchNameRow>(conn)
        .optional()
        .map_err(db::map_diesel_err)?;
    match store {
        Some(row) => Ok(row.name),
        None if branch == claim => Ok(String::new()),
        None => Err((
            StatusCode::FORBIDDEN,
            "Requested branch is outside the caller scope".to_string(),
        )),
    }
}

/// Availability and quantities exposed to the Retail stock table. Unlimited
/// items carry the `unlimited` availability and null quantities instead of
/// the raw negative sentinel, unavailable items carry no finite quantities,
/// and a known zero stays zero (#4419).
fn stock_quantities(view: &botpos::product_map::ProductView) -> (Value, Value) {
    match view.availability {
        "unlimited" | "unavailable" => (Value::Null, Value::Null),
        _ => (
            Value::from(view.stock),
            Value::from(view.available.unwrap_or(view.stock)),
        ),
    }
}

/// Confirmed sale statuses counted by the ranking read. Returned, refunded,
/// cancelled, voided and still-created orders never count as sales (#4419).
fn is_confirmed_order_status(status: &str) -> bool {
    matches!(
        status.trim().to_ascii_lowercase().as_str(),
        "completed" | "confirmed" | "paid" | "approved"
    )
}

/// Lists stock levels for the caller's branch from the authoritative POS
/// inventory merged with the Products catalog. Missing inventory is reported
/// unavailable, never as an empty store; known zero quantities stay zero
/// (#4419).
pub async fn list_stock(
    headers: HeaderMap,
    Query(query): Query<RetailReadQuery>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let scope = botcore::shared::tenant::branch_from_request(&headers, &mut conn);
    let (claim, branch) = read_branch(scope, &query)?;
    let branch_name = authorize_store(&mut conn, claim, branch).await?;
    if !relation_exists(&mut conn, "pos_products").await {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Inventory source unavailable: POS product inventory has not been initialized".to_string(),
        ));
    }
    let rows = botpos::product_map::load_pos_products(&mut conn, branch)
        .map_err(db::map_diesel_err)?;
    let has_products = botpos::product_map::relation_exists(&mut conn, "products")
        .map_err(db::map_diesel_err)?;
    let products = if has_products {
        Some(
            botpos::product_map::load_products_for_branch(&mut conn, branch)
                .map_err(db::map_diesel_err)?,
        )
    } else {
        None
    };
    let (effective, unmatched_products) = botpos::product_map::effective_products(rows, products);
    let mut items: Vec<Value> = effective
        .into_iter()
        .map(|(r, view)| {
            let (on_hand, available) = stock_quantities(&view);
            serde_json::json!({
                "id": r.id,
                "sku": r.sku,
                "product": view.name,
                "product_id": view.product_id.unwrap_or(r.id),
                "branch_id": branch,
                "branch_name": branch_name.clone(),
                "availability": view.availability,
                "on_hand": on_hand,
                "reserved": 0,
                "available": available,
                "min": Value::Null,
                "price": view.price.to_string(),
                "category": r.category,
                "active": view.active,
            })
        })
        .collect();
    for product in unmatched_products {
        if product.product_type != "physical"
            && product.product_type != "product"
            && product.product_type != "service"
        {
            continue;
        }
        let stock = i64::from(product.stock_quantity);
        let availability: &'static str = if !product.is_active {
            "unavailable"
        } else if stock < 0 {
            "unlimited"
        } else if stock == 0 {
            "out_of_stock"
        } else {
            "available"
        };
        let view = botpos::product_map::ProductView {
            product_id: Some(product.id),
            name: product.name,
            price: product.price,
            stock,
            active: product.is_active,
            availability,
            available: if product.is_active { Some(stock) } else { None },
        };
        let (on_hand, available) = stock_quantities(&view);
        items.push(serde_json::json!({
            "id": product.id,
            "sku": product.sku.unwrap_or_default(),
            "product": view.name,
            "product_id": product.id,
            "branch_id": branch,
            "branch_name": branch_name.clone(),
            "availability": view.availability,
            "on_hand": on_hand,
            "reserved": 0,
            "available": available,
            "min": Value::Null,
            "price": view.price.to_string(),
            "category": product.category.unwrap_or_else(|| "general".to_string()),
            "active": view.active,
        }));
    }
    Ok(axum::Json(Value::Array(items)))
}

fn period_start(period: Option<&str>) -> chrono::DateTime<chrono::Utc> {
    use chrono::{Duration, TimeZone, Utc};
    let now = Utc::now();
    match period.unwrap_or("today").trim().to_ascii_lowercase().as_str() {
        "30d" => now - Duration::days(30),
        "7d" => now - Duration::days(7),
        _ => Utc
            .from_utc_datetime(&now.date_naive().and_hms_opt(0, 0, 0).unwrap_or_default()),
    }
}

/// Lists top-selling products for the caller's branch/period from confirmed
/// POS orders. Cancelled, returned, refunded and unconfirmed orders are
/// excluded and a missing sales source is returned unavailable rather than as
/// zero demand (#4419).
pub async fn list_top_products(
    headers: HeaderMap,
    Query(query): Query<RetailReadQuery>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    use std::collections::HashMap;
    let since = period_start(query.period.as_deref());
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let scope = botcore::shared::tenant::branch_from_request(&headers, &mut conn);
    let (claim, branch) = read_branch(scope, &query)?;
    authorize_store(&mut conn, claim, branch).await?;
    if !relation_exists(&mut conn, "pos_orders").await {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Sales history unavailable: POS orders have not been initialized".to_string(),
        ));
    }
    #[derive(diesel::QueryableByName)]
    struct OrderRow {
        #[diesel(sql_type = diesel::sql_types::Jsonb)]
        items: Value,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
    }
    let rows: Vec<OrderRow> = diesel::sql_query(
        "SELECT items, coalesce(status, '') AS status FROM pos_orders
         WHERE branch_id = $1
           AND created_at >= $2
           AND lower(coalesce(status, '')) IN ('completed', 'confirmed', 'paid', 'approved')
         ORDER BY created_at DESC LIMIT 5000",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Timestamptz, _>(since)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;

    let mut totals: HashMap<Uuid, (i64, rust_decimal::Decimal)> = HashMap::new();
    for row in rows {
        if !is_confirmed_order_status(&row.status) {
            continue;
        }
        let Some(items) = row.items.as_array() else { continue };
        for item in items {
            let Some(product_id) = item
                .get("product_id")
                .and_then(|v| v.as_str())
                .and_then(|v| Uuid::parse_str(v).ok())
            else {
                continue;
            };
            let quantity = item.get("quantity").and_then(|v| v.as_i64()).unwrap_or(0);
            if quantity <= 0 {
                continue;
            }
            let Some(unit_price) = item
                .get("unit_price")
                .and_then(|v| v.as_str())
                .and_then(|v| v.parse::<rust_decimal::Decimal>().ok())
            else {
                continue;
            };
            let revenue = unit_price * rust_decimal::Decimal::from(quantity);
            let entry = totals.entry(product_id).or_insert((0, rust_decimal::Decimal::ZERO));
            entry.0 += quantity;
            entry.1 += revenue;
        }
    }

    let mut names: HashMap<Uuid, (String, String)> = HashMap::new();
    if relation_exists(&mut conn, "pos_products").await {
        let pos_rows = botpos::product_map::load_pos_products(&mut conn, branch)
            .map_err(db::map_diesel_err)?;
        let has_products = botpos::product_map::relation_exists(&mut conn, "products")
            .map_err(db::map_diesel_err)?;
        let products = if has_products {
            Some(
                botpos::product_map::load_products_for_branch(&mut conn, branch)
                    .map_err(db::map_diesel_err)?,
            )
        } else {
            None
        };
        let (effective, unmatched_products) =
            botpos::product_map::effective_products(pos_rows, products);
        for (row, view) in effective {
            let label = (row.sku, view.name);
            names.insert(row.id, label.clone());
            if let Some(product_id) = view.product_id {
                names.insert(product_id, label);
            }
        }
        for product in unmatched_products {
            names.insert(
                product.id,
                (product.sku.unwrap_or_default(), product.name),
            );
        }
    }

    let mut ranked: Vec<(Uuid, i64, rust_decimal::Decimal)> = totals
        .into_iter()
        .map(|(id, (quantity, revenue))| (id, quantity, revenue))
        .collect();
    ranked.sort_by(|a, b| {
        b.2.cmp(&a.2)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.0.cmp(&b.0))
    });
    let items: Vec<Value> = ranked
        .into_iter()
        .take(50)
        .map(|(id, quantity, revenue)| {
            let (sku, name) = names
                .get(&id)
                .cloned()
                .unwrap_or_else(|| (String::new(), format!("Product {id}")));
            serde_json::json!({
                "product_id": id,
                "sku": sku,
                "name": name,
                "product": name,
                "quantity": quantity,
                "revenue": revenue.round_dp(2).to_string(),
                "period": query.period.clone().unwrap_or_else(|| "today".to_string()),
            })
        })
        .collect();
    Ok(axum::Json(Value::Array(items)))
}

/// Counts confirmed orders for the caller's branch and selected period so the
/// Retail dashboard's Orders KPI is a truthful order count rather than a sum
/// of per-product quantities (#4657).
pub async fn orders_summary(
    headers: HeaderMap,
    Query(query): Query<RetailReadQuery>,
) -> Result<axum::Json<Value>, (StatusCode, String)> {
    let since = period_start(query.period.as_deref());
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let scope = botcore::shared::tenant::branch_from_request(&headers, &mut conn);
    let (claim, branch) = read_branch(scope, &query)?;
    authorize_store(&mut conn, claim, branch).await?;
    if !relation_exists(&mut conn, "pos_orders").await {
        return Err((
            StatusCode::SERVICE_UNAVAILABLE,
            "Sales history unavailable: POS orders have not been initialized".to_string(),
        ));
    }
    #[derive(diesel::QueryableByName)]
    struct OrderCountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        orders: i64,
    }
    let row: OrderCountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS orders FROM pos_orders
         WHERE branch_id = $1
           AND created_at >= $2
           AND lower(coalesce(status, '')) IN ('completed', 'confirmed', 'paid', 'approved')",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Timestamptz, _>(since)
    .get_result(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(axum::Json(serde_json::json!({
        "orders": row.orders,
        "period": query.period.unwrap_or_else(|| "today".to_string()),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use botpos::product_map::ProductView;
    use rust_decimal_macros::dec;

    #[test]
    fn unsigned_requests_never_inherit_global_stock_or_a_requested_store() {
        for branch_id in [None, Some("all".to_string()), Some(Uuid::new_v4().to_string())] {
            let query = RetailReadQuery { branch_id, period: None };
            assert!(matches!(
                read_branch(None, &query),
                Err((StatusCode::UNAUTHORIZED, _))
            ));
        }
    }

    fn view(stock: i64, availability: &'static str, available: Option<i64>) -> ProductView {
        ProductView {
            product_id: None,
            name: "Item".to_string(),
            price: dec!(10.00),
            stock,
            active: availability != "unavailable",
            availability,
            available,
        }
    }

    #[test]
    fn confirmed_sale_statuses_exclude_returns_unconfirmed_and_cancellations() {
        for status in ["completed", "Confirmed", " paid ", "APPROVED"] {
            assert!(is_confirmed_order_status(status), "{status} is confirmed");
        }
        for status in [
            "returned", "refunded", "cancelled", "canceled", "void", "voided", "created", "",
        ] {
            assert!(!is_confirmed_order_status(status), "{status} is not a sale");
        }
    }

    #[test]
    fn stock_quantities_keep_zero_and_never_expose_unlimited_sentinel() {
        assert_eq!(
            stock_quantities(&view(0, "out_of_stock", Some(0))),
            (Value::from(0_i64), Value::from(0_i64))
        );
        assert_eq!(
            stock_quantities(&view(12, "available", Some(12))),
            (Value::from(12_i64), Value::from(12_i64))
        );
        assert_eq!(
            stock_quantities(&view(-1, "unlimited", Some(-1))),
            (Value::Null, Value::Null)
        );
        assert_eq!(
            stock_quantities(&view(5, "unavailable", None)),
            (Value::Null, Value::Null)
        );
    }
}
