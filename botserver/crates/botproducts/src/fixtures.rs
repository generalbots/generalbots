//! Deterministic, idempotent, tenant/branch-scoped Products fixture (#4769).
//!
//! The static JSON fixture covers categories, products (active/inactive, low
//! stock, out of stock and unlimited), services (hourly/fixed/recurring) and
//! price lists with items. Every row id and foreign key is remapped from the
//! fixture's stable base id to a deterministic id for the supplied branch, so
//! two branches never collide and re-running for the same branch inserts no
//! duplicates and never overwrites an operator edit.

use super::*;
use diesel::prelude::*;
use uuid::Uuid;

pub const SAMPLE_CATALOG_FIXTURE: &str = include_str!("../fixtures/seed_catalog_4769.json");
const FIXTURE_TIMESTAMP: &str = "2026-12-01T09:00:00Z";

#[derive(Debug, Clone, Deserialize)]
struct CategoryFixture {
    id: Uuid,
    name: String,
    description: Option<String>,
    sort_order: i32,
    is_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct ProductFixture {
    id: Uuid,
    sku: Option<String>,
    name: String,
    description: Option<String>,
    category: Option<Uuid>,
    product_type: String,
    price: f64,
    cost: Option<f64>,
    currency: String,
    tax_rate: f64,
    unit: String,
    stock_quantity: i32,
    low_stock_threshold: i32,
    is_active: bool,
    is_public: bool,
    images: serde_json::Value,
    attributes: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
struct ServiceFixture {
    id: Uuid,
    name: String,
    description: Option<String>,
    category: Option<String>,
    service_type: String,
    hourly_rate: Option<f64>,
    fixed_price: Option<f64>,
    currency: String,
    duration_minutes: Option<i32>,
    is_active: bool,
    tax_rate: f64,
    attributes: serde_json::Value,
}

#[derive(Debug, Clone, Deserialize)]
struct PriceListFixture {
    id: Uuid,
    name: String,
    description: Option<String>,
    currency: String,
    is_default: bool,
    valid_from: Option<String>,
    valid_until: Option<String>,
    customer_group: Option<String>,
    discount_percent: f64,
    is_active: bool,
}

#[derive(Debug, Clone, Deserialize)]
struct PriceListItemFixture {
    id: Uuid,
    price_list_id: Uuid,
    product_id: Option<Uuid>,
    service_id: Option<Uuid>,
    price: f64,
    min_quantity: i32,
}

#[derive(Debug, Clone, Deserialize)]
struct CatalogFixtureFile {
    categories: Vec<CategoryFixture>,
    products: Vec<ProductFixture>,
    services: Vec<ServiceFixture>,
    price_lists: Vec<PriceListFixture>,
    price_list_items: Vec<PriceListItemFixture>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SampleCatalog {
    pub branch_id: Uuid,
    pub org_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub categories: Vec<ProductCategory>,
    pub products: Vec<Product>,
    pub services: Vec<Service>,
    pub price_lists: Vec<PriceList>,
    pub price_list_items: Vec<PriceListItem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSeedReport {
    pub branch_id: Uuid,
    pub inserted: usize,
    pub skipped: usize,
}

fn fixture_time() -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(FIXTURE_TIMESTAMP)
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|_| DateTime::UNIX_EPOCH)
}

/// Deterministic per-branch UUID: identical base + branch always yields the
/// same id; different branches yield different ids.
pub fn scoped_id(base: Uuid, branch_id: Uuid) -> Uuid {
    let base_bytes = base.as_bytes();
    let branch_bytes = branch_id.as_bytes();
    let mut bytes = [0u8; 16];
    for (index, slot) in bytes.iter_mut().enumerate() {
        *slot = base_bytes[index] ^ branch_bytes[index];
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
}

fn parse_date(value: Option<&str>) -> Option<NaiveDate> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .and_then(|text| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok())
}

/// Builds the scoped rows from the static fixture.
pub fn scoped_sample_catalog(
    branch_id: Uuid,
    org_id: Option<Uuid>,
    bot_id: Option<Uuid>,
) -> Result<SampleCatalog, String> {
    let file: CatalogFixtureFile =
        serde_json::from_str(SAMPLE_CATALOG_FIXTURE).map_err(|error| error.to_string())?;
    let now = fixture_time();
    let map = |base: Uuid| scoped_id(base, branch_id);

    let categories = file
        .categories
        .into_iter()
        .map(|item| ProductCategory {
            id: map(item.id),
            org_id,
            bot_id,
            branch_id,
            name: item.name,
            description: item.description,
            parent_id: None,
            image_url: None,
            sort_order: item.sort_order,
            is_active: item.is_active,
            created_at: now,
            display_order: None,
            updated_at: now,
        })
        .collect();

    let products = file
        .products
        .into_iter()
        .map(|item| {
            let category_id = item.category.map(&map);
            let category = category_id.map(|id| id.to_string());
            Product {
                id: map(item.id),
                org_id,
                bot_id,
                sku: item.sku,
                name: item.name,
                description: item.description,
                category,
                product_type: item.product_type,
                price: bd(item.price),
                cost: item.cost.map(bd),
                currency: item.currency,
                tax_rate: bd(item.tax_rate),
                unit: item.unit,
                stock_quantity: item.stock_quantity,
                low_stock_threshold: item.low_stock_threshold,
                is_active: item.is_active,
                images: item.images,
                attributes: item.attributes,
                created_at: now,
                updated_at: now,
                branch_id,
                category_id,
                is_public: item.is_public,
            }
        })
        .collect();

    let services = file
        .services
        .into_iter()
        .map(|item| Service {
            id: map(item.id),
            org_id: org_id.unwrap_or(Uuid::nil()),
            bot_id: bot_id.unwrap_or(Uuid::nil()),
            branch_id,
            name: item.name,
            description: item.description,
            category: item.category,
            service_type: item.service_type,
            hourly_rate: item.hourly_rate.map(bd),
            fixed_price: item.fixed_price.map(bd),
            currency: item.currency,
            duration_minutes: item.duration_minutes,
            is_active: item.is_active,
            attributes: item.attributes,
            created_at: now,
            updated_at: now,
            tax_rate: bd(item.tax_rate),
        })
        .collect();

    let price_lists = file
        .price_lists
        .into_iter()
        .map(|item| PriceList {
            id: map(item.id),
            org_id: org_id.unwrap_or(Uuid::nil()),
            bot_id: bot_id.unwrap_or(Uuid::nil()),
            name: item.name,
            description: item.description,
            currency: item.currency,
            is_default: item.is_default,
            valid_from: parse_date(item.valid_from.as_deref()),
            valid_until: parse_date(item.valid_until.as_deref()),
            customer_group: item.customer_group,
            discount_percent: bd(item.discount_percent),
            is_active: item.is_active,
            created_at: now,
            updated_at: now,
            branch_id,
        })
        .collect();

    let price_list_items = file
        .price_list_items
        .into_iter()
        .map(|item| PriceListItem {
            id: map(item.id),
            price_list_id: map(item.price_list_id),
            product_id: item.product_id.map(&map),
            service_id: item.service_id.map(&map),
            price: bd(item.price),
            min_quantity: item.min_quantity,
            created_at: now,
        })
        .collect();

    Ok(SampleCatalog {
        branch_id,
        org_id,
        bot_id,
        categories,
        products,
        services,
        price_lists,
        price_list_items,
    })
}

/// Convenience helper for callers that only need the base fixture shape.
pub fn sample_catalog_fixture() -> Result<SampleCatalog, String> {
    scoped_sample_catalog(Uuid::nil(), None, None)
}

/// Seeds the deterministic sample catalog for one branch.
///
/// Existing rows with the same deterministic id are skipped (never overwritten
/// and never duplicated), which keeps operator edits intact on reruns.
pub fn seed_sample_catalog(
    conn: &mut diesel::PgConnection,
    branch_id: Uuid,
    org_id: Option<Uuid>,
    bot_id: Option<Uuid>,
) -> Result<CatalogSeedReport, String> {
    let catalog = scoped_sample_catalog(branch_id, org_id, bot_id)?;
    let mut inserted = 0usize;
    let mut skipped = 0usize;

    for category in &catalog.categories {
        let rows = diesel::insert_into(product_categories::table)
            .values(category)
            .on_conflict_do_nothing()
            .execute(conn)
            .map_err(|error| format!("seed category {}: {error}", category.name))?;
        if rows > 0 {
            inserted += 1;
        } else {
            skipped += 1;
        }
    }
    for product in &catalog.products {
        let rows = diesel::insert_into(products::table)
            .values(product)
            .on_conflict_do_nothing()
            .execute(conn)
            .map_err(|error| format!("seed product {}: {error}", product.name))?;
        if rows > 0 {
            inserted += 1;
        } else {
            skipped += 1;
        }
    }
    for service in &catalog.services {
        let rows = diesel::insert_into(services::table)
            .values(service)
            .on_conflict_do_nothing()
            .execute(conn)
            .map_err(|error| format!("seed service {}: {error}", service.name))?;
        if rows > 0 {
            inserted += 1;
        } else {
            skipped += 1;
        }
    }
    for list in &catalog.price_lists {
        let rows = diesel::insert_into(price_lists::table)
            .values(list)
            .on_conflict_do_nothing()
            .execute(conn)
            .map_err(|error| format!("seed price list {}: {error}", list.name))?;
        if rows > 0 {
            inserted += 1;
        } else {
            skipped += 1;
        }
    }
    for item in &catalog.price_list_items {
        let rows = diesel::insert_into(price_list_items::table)
            .values(item)
            .on_conflict_do_nothing()
            .execute(conn)
            .map_err(|error| format!("seed price list item {}: {error}", item.id))?;
        if rows > 0 {
            inserted += 1;
        } else {
            skipped += 1;
        }
    }

    Ok(CatalogSeedReport {
        branch_id,
        inserted,
        skipped,
    })
}
