//! Stock readers and row mapping shared by the Retail stock table (#4419).
//!
//! Retail-owned `retail_product_stock` rows carry an explicit minimum and
//! store association, while POS inventory is merged in when the register has
//! been initialized. Both sources keep known zero quantities and never expose
//! the negative unlimited sentinel.

use std::collections::{HashMap, HashSet};

use botpos::product_map::{PosRow, ProductRow, ProductView};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Numeric, Text, Uuid as SqlUuid};
use rust_decimal::Decimal;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::db::map_diesel_err;

#[derive(diesel::QueryableByName)]
pub(crate) struct RetailStockRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub store_id: Uuid,
    #[diesel(sql_type = Text)]
    pub store_name: String,
    #[diesel(sql_type = Text)]
    pub sku: String,
    #[diesel(sql_type = Text)]
    pub product: String,
    #[diesel(sql_type = Text)]
    pub category: String,
    #[diesel(sql_type = Numeric)]
    pub price: Decimal,
    #[diesel(sql_type = BigInt)]
    pub on_hand: i64,
    #[diesel(sql_type = BigInt)]
    pub reserved: i64,
    #[diesel(sql_type = BigInt)]
    pub min_stock: i64,
    #[diesel(sql_type = Bool)]
    pub active: bool,
}

pub(crate) fn load_retail_stock_rows(
    conn: &mut diesel::PgConnection,
    workspace: Uuid,
    store: Option<Uuid>,
) -> QueryResult<Vec<RetailStockRow>> {
    let select = "SELECT s.id, s.store_id, coalesce(b.name, '') AS store_name, s.sku, \
                  s.product, s.category, s.price, s.on_hand, s.reserved, s.min_stock, s.active \
                  FROM retail_product_stock s \
                  LEFT JOIN retail_branches b ON b.id = s.store_id AND b.branch_id = s.branch_id \
                  WHERE s.branch_id = $1";
    match store {
        Some(store_id) => diesel::sql_query(format!(
            "{select} AND s.store_id = $2 ORDER BY s.sku ASC LIMIT 1000"
        ))
        .bind::<SqlUuid, _>(workspace)
        .bind::<SqlUuid, _>(store_id)
        .load::<RetailStockRow>(conn),
        None => diesel::sql_query(format!(
            "{select} ORDER BY s.sku ASC, b.name ASC LIMIT 1000"
        ))
        .bind::<SqlUuid, _>(workspace)
        .load::<RetailStockRow>(conn),
    }
}

/// Availability and quantities exposed to the Retail stock table. Unlimited
/// items carry the `unlimited` availability and null quantities instead of
/// the raw negative sentinel, unavailable items carry no finite quantities,
/// and a known zero stays zero (#4419).
pub(crate) fn stock_quantities(view: &ProductView) -> (Value, Value) {
    match view.availability {
        "unlimited" | "unavailable" => (Value::Null, Value::Null),
        _ => (
            Value::from(view.stock),
            Value::from(view.available.unwrap_or(view.stock)),
        ),
    }
}

fn retail_availability(row: &RetailStockRow) -> &'static str {
    if !row.active {
        "unavailable"
    } else if row.on_hand < 0 {
        "unlimited"
    } else if row.on_hand - row.reserved <= 0 {
        "out_of_stock"
    } else {
        "available"
    }
}

pub(crate) fn retail_stock_items(
    rows: Vec<RetailStockRow>,
    fallback_branch_name: &str,
    requested_store: Option<Uuid>,
) -> (Vec<Value>, HashMap<String, i64>) {
    let mut items = Vec::with_capacity(rows.len());
    let mut min_by_sku = HashMap::new();
    for row in rows {
        let availability = retail_availability(&row);
        let view = ProductView {
            product_id: Some(row.id),
            name: row.product.clone(),
            price: row.price,
            stock: row.on_hand,
            active: row.active,
            availability,
            available: if row.active {
                Some(row.on_hand - row.reserved)
            } else {
                None
            },
        };
        let (on_hand, available) = stock_quantities(&view);
        let branch_name = if !row.store_name.trim().is_empty() {
            row.store_name.clone()
        } else if requested_store == Some(row.store_id) {
            fallback_branch_name.to_string()
        } else {
            String::new()
        };
        if !row.sku.trim().is_empty() {
            min_by_sku.insert(row.sku.clone(), row.min_stock);
        }
        items.push(json!({
            "id": row.id,
            "sku": row.sku,
            "product": row.product,
            "product_id": row.id,
            "branch_id": row.store_id,
            "branch_name": branch_name,
            "availability": availability,
            "on_hand": on_hand,
            "reserved": row.reserved,
            "available": available,
            "min": Value::from(row.min_stock),
            "price": row.price.to_string(),
            "category": row.category,
            "active": row.active,
        }));
    }
    (items, min_by_sku)
}

pub(crate) fn pos_stock_items(
    effective: Vec<(PosRow, ProductView)>,
    unmatched: Vec<ProductRow>,
    branch: Uuid,
    branch_name: &str,
    min_by_sku: &HashMap<String, i64>,
) -> Vec<Value> {
    let mut items: Vec<Value> = effective
        .into_iter()
        .map(|(row, view)| {
            let (on_hand, available) = stock_quantities(&view);
            let minimum = min_by_sku
                .get(&row.sku)
                .map(|value| Value::from(*value))
                .unwrap_or(Value::Null);
            json!({
                "id": row.id,
                "sku": row.sku,
                "product": view.name,
                "product_id": view.product_id.unwrap_or(row.id),
                "branch_id": branch,
                "branch_name": branch_name,
                "availability": view.availability,
                "on_hand": on_hand,
                "reserved": 0,
                "available": available,
                "min": minimum,
                "price": view.price.to_string(),
                "category": row.category,
                "active": view.active,
            })
        })
        .collect();
    for product in unmatched {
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
        let view = ProductView {
            product_id: Some(product.id),
            name: product.name.clone(),
            price: product.price,
            stock,
            active: product.is_active,
            availability,
            available: if product.is_active { Some(stock) } else { None },
        };
        let (on_hand, available) = stock_quantities(&view);
        let sku = product.sku.clone().unwrap_or_default();
        let minimum = min_by_sku
            .get(&sku)
            .map(|value| Value::from(*value))
            .unwrap_or(Value::Null);
        items.push(json!({
            "id": product.id,
            "sku": sku,
            "product": view.name,
            "product_id": product.id,
            "branch_id": branch,
            "branch_name": branch_name,
            "availability": view.availability,
            "on_hand": on_hand,
            "reserved": 0,
            "available": available,
            "min": minimum,
            "price": view.price.to_string(),
            "category": product.category.unwrap_or_else(|| "general".to_string()),
            "active": view.active,
        }));
    }
    items
}

fn row_key(item: &Value) -> String {
    let branch = item
        .get("branch_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let sku = item.get("sku").and_then(Value::as_str).unwrap_or_default();
    format!("{branch}|{sku}")
}

/// Retail stock rows take precedence over POS catalog mirrors for the same
/// store/SKU so the explicit minimum and on-hand reading are not duplicated.
pub(crate) fn merge_stock_items(retail: Vec<Value>, pos: Vec<Value>) -> Vec<Value> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut items = Vec::with_capacity(retail.len() + pos.len());
    for item in retail {
        let key = row_key(&item);
        let sku = item.get("sku").and_then(Value::as_str).unwrap_or_default();
        if !sku.is_empty() {
            seen.insert(key);
        }
        items.push(item);
    }
    for item in pos {
        let key = row_key(&item);
        let sku = item.get("sku").and_then(Value::as_str).unwrap_or_default();
        if !sku.is_empty() && seen.contains(&key) {
            continue;
        }
        if !sku.is_empty() {
            seen.insert(key);
        }
        items.push(item);
    }
    items
}

pub(crate) fn load_retail_stock(
    conn: &mut diesel::PgConnection,
    workspace: Uuid,
    branch: Uuid,
    fallback_branch_name: &str,
) -> Result<Vec<Value>, (axum::http::StatusCode, String)> {
    let requested = if branch == workspace { None } else { Some(branch) };
    let rows = load_retail_stock_rows(conn, workspace, requested).map_err(map_diesel_err)?;
    Ok(retail_stock_items(rows, fallback_branch_name, requested).0)
}

#[cfg(test)]
mod stock_merge_tests {
    use super::*;
    use rust_decimal_macros::dec;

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

    #[test]
    fn retail_rows_keep_min_and_override_duplicate_pos_rows() {
        let store = Uuid::new_v4();
        let row = RetailStockRow {
            id: Uuid::new_v4(),
            store_id: store,
            store_name: "Downtown".to_string(),
            sku: "SKU-1".to_string(),
            product: "Mug".to_string(),
            category: "home".to_string(),
            price: dec!(24.90),
            on_hand: 3,
            reserved: 0,
            min_stock: 5,
            active: true,
        };
        let (retail, mins) = retail_stock_items(vec![row], "", Some(store));
        assert_eq!(retail[0]["min"], 5);
        assert_eq!(retail[0]["branch_id"], serde_json::json!(store));
        assert_eq!(mins.get("SKU-1"), Some(&5));
        let duplicate = json!({"branch_id": store, "sku": "SKU-1", "product": "Mug"});
        let merged = merge_stock_items(retail, vec![duplicate]);
        assert_eq!(merged.len(), 1, "retail row wins over POS mirror");
    }
}
