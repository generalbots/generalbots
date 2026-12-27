//! Authoritative item lookup shared by the POS register and checkout (#4439).
//!
//! The register (`pos_products`) is mapped to the sellable Products item
//! (`products`) by an explicit stored id or, while the mapping is not stored
//! yet, by an exact SKU inside the same verified branch. Names are never
//! matched and nothing is copied into a second catalog. A register row without
//! a Products match stays a standalone register item.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Numeric, Text, Timestamptz, Uuid as SqlUuid};
use diesel::OptionalExtension;
use rust_decimal::Decimal;
use uuid::Uuid;

#[derive(Debug, Clone, diesel::QueryableByName)]
pub struct PosRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Text)]
    pub sku: String,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Numeric)]
    pub price: Decimal,
    #[diesel(sql_type = BigInt)]
    pub stock: i64,
    #[diesel(sql_type = Text)]
    pub category: String,
    #[diesel(sql_type = Bool)]
    pub active: bool,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub product_id: Option<Uuid>,
}

#[derive(Debug, Clone, diesel::QueryableByName)]
pub struct ProductRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub org_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    pub bot_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<Text>)]
    pub sku: Option<String>,
    #[diesel(sql_type = Text)]
    pub name: String,
    #[diesel(sql_type = Nullable<Text>)]
    pub category: Option<String>,
    #[diesel(sql_type = Text)]
    pub product_type: String,
    #[diesel(sql_type = Numeric)]
    pub price: Decimal,
    #[diesel(sql_type = Numeric)]
    pub tax_rate: Decimal,
    #[diesel(sql_type = Integer)]
    pub stock_quantity: i32,
    #[diesel(sql_type = Bool)]
    pub is_active: bool,
    #[diesel(sql_type = Timestamptz)]
    pub created_at: DateTime<Utc>,
}

const POS_COLUMNS: &str = "id, sku, name, price, stock, category, active, created_at, product_id";
const PRODUCT_COLUMNS: &str =
    "id, org_id, bot_id, sku, name, category, product_type, price, tax_rate, stock_quantity, is_active, created_at";

#[derive(diesel::QueryableByName)]
struct ExistsRow {
    #[diesel(sql_type = Bool)]
    present: bool,
}

pub fn relation_exists(
    conn: &mut PgConnection,
    name: &str,
) -> QueryResult<bool> {
    diesel::sql_query("SELECT to_regclass($1) IS NOT NULL AS present")
        .bind::<Text, _>(name)
        .get_result::<ExistsRow>(conn)
        .map(|row| row.present)
}

pub fn load_pos_products(
    conn: &mut PgConnection,
    branch: Uuid,
) -> QueryResult<Vec<PosRow>> {
    diesel::sql_query(format!(
        "SELECT {POS_COLUMNS} FROM pos_products WHERE branch_id = $1 ORDER BY name ASC LIMIT 500"
    ))
    .bind::<SqlUuid, _>(branch)
    .load::<PosRow>(conn)
}

pub(crate) fn find_pos_product_by_sku(
    conn: &mut PgConnection,
    branch: Uuid,
    sku: &str,
) -> QueryResult<Option<PosRow>> {
    diesel::sql_query(format!(
        "SELECT {POS_COLUMNS} FROM pos_products \
         WHERE branch_id = $1 AND sku = $2 LIMIT 1"
    ))
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(sku)
    .get_result::<PosRow>(conn)
    .optional()
}

pub(crate) fn lock_pos_product(
    conn: &mut PgConnection,
    branch: Uuid,
    id: Uuid,
) -> QueryResult<Option<PosRow>> {
    diesel::sql_query(format!(
        "SELECT {POS_COLUMNS} FROM pos_products \
         WHERE id = $1 AND branch_id = $2 FOR UPDATE"
    ))
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .get_result::<PosRow>(conn)
    .optional()
}

pub(crate) fn lock_product_by_id(
    conn: &mut PgConnection,
    branch: Uuid,
    id: Uuid,
) -> QueryResult<Option<ProductRow>> {
    diesel::sql_query(format!(
        "SELECT {PRODUCT_COLUMNS} FROM products \
         WHERE id = $1 AND branch_id = $2 FOR UPDATE"
    ))
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .get_result::<ProductRow>(conn)
    .optional()
}

pub(crate) fn find_product_by_id(
    conn: &mut PgConnection,
    branch: Uuid,
    id: Uuid,
) -> QueryResult<Option<ProductRow>> {
    diesel::sql_query(format!(
        "SELECT {PRODUCT_COLUMNS} FROM products \
         WHERE id = $1 AND branch_id = $2 LIMIT 1"
    ))
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(branch)
    .get_result::<ProductRow>(conn)
    .optional()
}

pub(crate) fn lock_products_by_sku(
    conn: &mut PgConnection,
    branch: Uuid,
    sku: &str,
) -> QueryResult<Vec<ProductRow>> {
    diesel::sql_query(format!(
        "SELECT {PRODUCT_COLUMNS} FROM products \
         WHERE branch_id = $1 AND sku = $2 FOR UPDATE"
    ))
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(sku)
    .load::<ProductRow>(conn)
}

pub(crate) fn find_products_by_sku(
    conn: &mut PgConnection,
    branch: Uuid,
    sku: &str,
) -> QueryResult<Vec<ProductRow>> {
    diesel::sql_query(format!(
        "SELECT {PRODUCT_COLUMNS} FROM products \
         WHERE branch_id = $1 AND sku = $2"
    ))
    .bind::<SqlUuid, _>(branch)
    .bind::<Text, _>(sku)
    .load::<ProductRow>(conn)
}

pub fn load_products_for_branch(
    conn: &mut PgConnection,
    branch: Uuid,
) -> QueryResult<Vec<ProductRow>> {
    diesel::sql_query(format!(
        "SELECT {PRODUCT_COLUMNS} FROM products WHERE branch_id = $1"
    ))
    .bind::<SqlUuid, _>(branch)
    .load::<ProductRow>(conn)
}

pub(crate) fn link_pos_product(
    conn: &mut PgConnection,
    branch: Uuid,
    pos_id: Uuid,
    product_id: Uuid,
) -> QueryResult<usize> {
    diesel::sql_query(
        "UPDATE pos_products SET product_id = $3 \
         WHERE id = $1 AND branch_id = $2 AND product_id IS NULL",
    )
    .bind::<SqlUuid, _>(pos_id)
    .bind::<SqlUuid, _>(branch)
    .bind::<SqlUuid, _>(product_id)
    .execute(conn)
}

/// Rates are stored by the Products form as a percentage (`7.5`) while older
/// rows and the pricing helper store a fraction (`0.075`). Both describe the
/// same applicable tax; zero stays zero.
pub(crate) fn tax_rate_fraction(rate: Decimal) -> Decimal {
    if rate > Decimal::ONE {
        rate / Decimal::from(100)
    } else {
        rate
    }
}

pub fn effective_products(
    rows: Vec<PosRow>,
    products: Option<Vec<ProductRow>>,
) -> (Vec<(PosRow, ProductView)>, Vec<ProductRow>) {
    let mut by_id: HashMap<Uuid, ProductRow> = HashMap::new();
    let mut by_sku: HashMap<String, Vec<ProductRow>> = HashMap::new();
    let all_products = products.unwrap_or_default();
    for product in &all_products {
        if let Some(sku) = product.sku.as_deref().filter(|value| !value.trim().is_empty()) {
            by_sku.entry(sku.to_string()).or_default().push(product.clone());
        }
        by_id.insert(product.id, product.clone());
    }
    let effective: Vec<(PosRow, ProductView)> = rows
        .into_iter()
        .map(|row| {
            let managed = match row.product_id {
                Some(id) => by_id.get(&id).cloned(),
                None if !row.sku.trim().is_empty() => match by_sku.get(&row.sku) {
                    Some(matches) if matches.len() == 1 => matches.first().cloned(),
                    _ => None,
                },
                None => None,
            };
            let ambiguous = row.product_id.is_none()
                && !row.sku.trim().is_empty()
                && by_sku
                    .get(&row.sku)
                    .map(|matches| matches.len() > 1)
                    .unwrap_or(false);
            let missing_mapping =
                row.product_id.is_some() && managed.is_none();
            let view = if let Some(product) = managed.clone() {
                let active = row.active && product.is_active;
                let stock = i64::from(product.stock_quantity);
                product_view(
                    product.id,
                    product.name,
                    product.price,
                    stock,
                    active,
                )
            } else if ambiguous || missing_mapping {
                ProductView {
                    product_id: row.product_id,
                    name: row.name.clone(),
                    price: row.price,
                    stock: 0,
                    active: false,
                    availability: "unavailable",
                    available: None,
                }
            } else {
                product_view_standalone(&row)
            };
            (row, view)
        })
        .collect();
    let matched: std::collections::HashSet<Uuid> = effective
        .iter()
        .filter_map(|(_, view)| view.product_id)
        .collect();
    let unmatched = all_products
        .into_iter()
        .filter(|product| !matched.contains(&product.id))
        .collect();
    (effective, unmatched)
}

#[derive(Debug, Clone)]
pub struct ProductView {
    pub product_id: Option<Uuid>,
    pub name: String,
    pub price: Decimal,
    pub stock: i64,
    pub active: bool,
    pub availability: &'static str,
    pub available: Option<i64>,
}

fn product_view(
    product_id: Uuid,
    name: String,
    price: Decimal,
    stock: i64,
    active: bool,
) -> ProductView {
    let availability = if !active {
        "unavailable"
    } else if stock < 0 {
        "unlimited"
    } else if stock == 0 {
        "out_of_stock"
    } else {
        "available"
    };
    ProductView {
        product_id: Some(product_id),
        name,
        price,
        stock,
        active,
        availability,
        available: if active { Some(stock) } else { None },
    }
}

fn product_view_standalone(row: &PosRow) -> ProductView {
    let availability = if !row.active {
        "unavailable"
    } else if row.stock < 0 {
        "unlimited"
    } else if row.stock == 0 {
        "out_of_stock"
    } else {
        "available"
    };
    ProductView {
        product_id: None,
        name: row.name.clone(),
        price: row.price,
        stock: row.stock,
        active: row.active,
        availability,
        available: if row.active { Some(row.stock) } else { None },
    }
}
