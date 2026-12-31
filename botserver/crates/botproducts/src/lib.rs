

pub mod cloud_offers;
pub mod commercial_scope;
mod cloud_offers_api;
pub use cloud_offers_api::*;
pub mod inventory;
pub mod scope;
pub mod pos;
pub mod partner_plan;
pub mod pricing;
pub mod routes;
pub mod schema;
pub mod seed;
pub mod service_tax;

use axum::{
    http::HeaderMap,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse},
    routing::{get, post, put},
    Json, Router,
};

use bigdecimal::{BigDecimal, ToPrimitive};
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{
    inventory_movements, price_list_items, price_lists, product_categories, product_variants,
    products, services,
};

pub use botlib::db_pool::DbPool;

pub type GetDefaultBotFn = fn(&mut diesel::PgConnection) -> Uuid;

pub struct ProductsState {
    pub pool: Arc<DbPool>,
    pub get_default_bot: Option<GetDefaultBotFn>,
}

/// Field order matches the canonical `products` declaration in
/// `botschema::billing` (issue #1497): `Queryable` binds positionally, so every
/// column the database has must appear here in its physical order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Queryable, Insertable, AsChangeset)]
#[diesel(table_name = products)]
pub struct Product {
    pub id: Uuid,
    pub org_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub sku: Option<String>,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub product_type: String,
    pub price: BigDecimal,
    pub cost: Option<BigDecimal>,
    pub currency: String,
    pub tax_rate: BigDecimal,
    pub unit: String,
    pub stock_quantity: i32,
    pub low_stock_threshold: i32,
    pub is_active: bool,
    pub images: serde_json::Value,
    pub attributes: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
    pub category_id: Option<Uuid>,
    pub is_public: bool,
}

/// Field order matches the canonical `services` declaration in
/// `botschema::billing` (issue #1497): `Queryable` binds positionally, and the
/// previous revision named four columns (`sku`, `price`, `is_recurring`,
/// `billing_cycle`) no migration ever created on this table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Queryable, Insertable, AsChangeset)]
#[diesel(table_name = services)]
pub struct Service {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub branch_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    pub service_type: String,
    pub hourly_rate: Option<BigDecimal>,
    pub fixed_price: Option<BigDecimal>,
    pub currency: String,
    pub duration_minutes: Option<i32>,
    pub is_active: bool,
    pub attributes: serde_json::Value,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub tax_rate: BigDecimal,
}

/// Field order matches the canonical `product_categories` declaration; the
/// database makes `org_id`/`bot_id` nullable, and adds
/// `display_order`/`updated_at`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = product_categories)]
pub struct ProductCategory {
    pub id: Uuid,
    pub org_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub branch_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub parent_id: Option<Uuid>,
    pub image_url: Option<String>,
    pub sort_order: i32,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub display_order: Option<i32>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Queryable, Insertable, AsChangeset)]
#[diesel(table_name = price_lists)]
pub struct PriceList {
    pub id: Uuid,
    // Added by `6.0.10-01-products`; the branch owns both.
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub currency: String,
    pub is_default: bool,
    pub valid_from: Option<NaiveDate>,
    pub valid_until: Option<NaiveDate>,
    pub customer_group: Option<String>,
    pub discount_percent: BigDecimal,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = price_list_items)]
pub struct PriceListItem {
    pub id: Uuid,
    pub price_list_id: Uuid,
    pub product_id: Option<Uuid>,
    pub service_id: Option<Uuid>,
    pub price: BigDecimal,
    pub min_quantity: i32,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = inventory_movements)]
pub struct InventoryMovement {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub product_id: Uuid,
    pub movement_type: String,
    pub quantity: i32,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
    pub notes: Option<String>,
    pub created_by: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = product_variants)]
pub struct ProductVariant {
    pub id: Uuid,
    pub product_id: Uuid,
    pub sku: Option<String>,
    pub name: String,
    pub price_adjustment: BigDecimal,
    pub stock_quantity: i32,
    pub attributes: serde_json::Value,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub global_trade_number: Option<String>,
    pub net_weight: Option<BigDecimal>,
    pub gross_weight: Option<BigDecimal>,
    pub width: Option<BigDecimal>,
    pub height: Option<BigDecimal>,
    pub length: Option<BigDecimal>,
    pub color: Option<String>,
    pub size: Option<String>,
    pub images: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct CreateProductRequest {
    pub name: String,
    pub description: Option<String>,
    pub sku: Option<String>,
    pub category: Option<String>,
    pub product_type: Option<String>,
    pub price: f64,
    pub cost: Option<f64>,
    pub currency: Option<String>,
    pub tax_rate: Option<f64>,
    pub unit: Option<String>,
    pub stock_quantity: Option<i32>,
    pub low_stock_threshold: Option<i32>,
    pub images: Option<Vec<String>>,
    pub status: Option<String>,
    pub is_active: Option<bool>,
}

/// Partial product update. Omitted fields are preserved; nullable fields accept
/// an explicit `null`/blank value to clear, while numeric zero is a real value.
pub use update_product::UpdateProductRequest;

#[derive(Debug, Deserialize)]
pub struct CreateServiceRequest {
    pub name: String,
    pub description: Option<String>,
    pub category: Option<String>,
    #[serde(default, alias = "billing_type")]
    pub service_type: Option<String>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub hourly_rate: Option<f64>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub fixed_price: Option<f64>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub price: Option<f64>,
    pub currency: Option<String>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_integer")]
    pub duration_minutes: Option<i32>,
    pub unit: Option<String>,
    pub status: Option<String>,
    pub is_active: Option<bool>,
    pub billing_cycle: Option<String>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_integer")]
    pub trial_days: Option<i32>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub min_hours: Option<f64>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub max_hours: Option<f64>,
    pub taxable: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateServiceRequest {
    pub name: Option<String>,
    pub description: Option<String>,
    pub category: Option<String>,
    #[serde(default, alias = "billing_type")]
    pub service_type: Option<String>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub hourly_rate: Option<f64>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub fixed_price: Option<f64>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub price: Option<f64>,
    pub currency: Option<String>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_integer")]
    pub duration_minutes: Option<i32>,
    pub unit: Option<String>,
    pub is_active: Option<bool>,
    pub status: Option<String>,
    pub billing_cycle: Option<String>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_integer")]
    pub trial_days: Option<i32>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub min_hours: Option<f64>,
    #[serde(default, deserialize_with = "service_rules::deserialize_optional_amount")]
    pub max_hours: Option<f64>,
    pub taxable: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCategoryRequest {
    pub name: String,
    pub description: Option<String>,
    pub parent_id: Option<Uuid>,
    pub image_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePriceListRequest {
    pub name: String,
    pub description: Option<String>,
    pub currency: Option<String>,
    pub discount_percent: Option<f64>,
    pub customer_group: Option<String>,
    pub valid_from: Option<String>,
    pub valid_until: Option<String>,
    pub is_default: Option<bool>,
    pub is_active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct AdjustStockRequest {
    pub quantity: i32,
    pub movement_type: String,
    pub notes: Option<String>,
    pub reference_type: Option<String>,
    pub reference_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    /// Require the authenticated seller catalog, including cookie sessions.
    pub seller_catalog: Option<bool>,
    pub search: Option<String>,
    pub category: Option<String>,
    pub is_active: Option<bool>,
    pub low_stock: Option<bool>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    #[serde(rename = "type", alias = "service_type")]
    pub service_type: Option<String>,
    pub currency: Option<String>,
    /// Explicit commercial scope selectors (#4225). Never inferred from email.
    pub installation_id: Option<Uuid>,
    pub provider_id: Option<Uuid>,
    pub customer_account_id: Option<Uuid>,
    pub customer_branch_id: Option<Uuid>,
    pub service_scope: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ProductQuery {
    pub category: Option<String>,
    pub status: Option<String>,
    pub limit: Option<i64>,
    #[serde(rename = "type", alias = "service_type")]
    pub service_type: Option<String>,
    pub currency: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SearchQuery {
    pub q: Option<String>,
}

/// Parse the `status` values used by the Products forms (`active`/`inactive`,
/// also legacy yes/no and boolean spellings) into `is_active`.
pub(crate) fn parse_active_status(status: &str) -> Option<bool> {
    match status.trim().to_ascii_lowercase().as_str() {
        "active" | "yes" | "true" | "1" | "enabled" => Some(true),
        "inactive" | "no" | "false" | "0" | "disabled" => Some(false),
        _ => None,
    }
}

pub(crate) fn status_is_active(
    is_active: Option<bool>,
    status: Option<&str>,
    fallback: bool,
) -> bool {
    match is_active {
        Some(value) => value,
        None => status
            .and_then(parse_active_status)
            .unwrap_or(fallback),
    }
}

/// Normalize a 3-letter ISO currency code submitted by the form (`usd` -> `USD`).
pub(crate) fn normalize_currency(raw: Option<&str>, default: &str) -> Result<String, ()> {
    let value = raw
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(default)
        .to_ascii_uppercase();
    if value.len() == 3 && value.bytes().all(|byte| byte.is_ascii_uppercase()) {
        Ok(value)
    } else {
        Err(())
    }
}

/// The negative sentinel is unlimited. Zero is a finite stock quantity.
fn finite_stock() -> diesel::dsl::Ge<products::stock_quantity, i32> {
    products::stock_quantity.ge(0)
}

fn low_stock() -> diesel::dsl::And<
    diesel::dsl::Ge<products::stock_quantity, i32>,
    diesel::dsl::Le<products::stock_quantity, products::low_stock_threshold>,
> {
    finite_stock().and(products::stock_quantity.le(products::low_stock_threshold))
}

mod get_bot_context;
mod bd;
mod create_product;
mod update_product;
mod adjust_stock;
mod service_handlers;
mod service_rules;
mod list_price_lists;
mod price_list_write;
mod category_handlers;
mod handle_products_items;
mod handle_products_search;
mod handle_products_pricelists;
mod handle_product_detail_view;
mod product_actions;
mod service_views;
mod catalog_views;
mod errors;
mod write_scope;
mod requests;
pub mod fixtures;

pub use get_bot_context::*;
use bd::*;
pub use create_product::*;
pub use update_product::update_product;
pub use adjust_stock::*;
pub use service_handlers::*;
pub use list_price_lists::*;
pub use price_list_write::*;
pub use category_handlers::*;
use handle_products_items::*;
use handle_products_search::*;
use handle_products_pricelists::*;
pub use handle_product_detail_view::*;
use product_actions::*;
use service_views::*;
use catalog_views::*;
pub use errors::*;
pub use requests::*;
use write_scope::*;

#[cfg(test)]
#[path = "write_scope_tests.rs"]
mod write_scope_tests;

#[cfg(test)]
#[path = "fixtures_tests.rs"]
mod fixtures_tests;
