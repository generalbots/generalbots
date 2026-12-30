//! Retail management (Bling-style): product variations, stock by branch,
//! price lists, promotions, NFCe integration (via `botbrazil`), simplified
//! POS interface.

#![deny(missing_docs)]
#![deny(unsafe_code)]

pub mod product;
pub mod stock;
pub mod pricing;
pub mod promotion;
pub mod pos;
pub mod db;
pub mod mutations;
pub mod edits;

mod schema;
pub use schema::ensure_schema;
mod fixtures;
mod validation;
mod stock_merge;
mod inventory;
mod prices;
mod promotions;
mod suppliers;

use axum::Router;
use diesel::PgConnection;

pub use product::{Product, Variation, VariationKind, ProductStatus};
pub use stock::{StockLevel, StockMovement, MovementKind, Branch};
pub use pricing::{PriceList, PriceListEntry, PriceTier};
pub use promotion::{Promotion, DiscountKind, PromotionWindow};
pub use pos::{PosSession, PosLineItem, PosSale, PosPayment, PosError, PaymentMethod};

/// Ensures the Retail tables and the deterministic sample-tenant fixture.
///
/// The sample-data service calls this during its independent Retail seed
/// domain, while request handlers call the same path lazily as a recovery for
/// databases that were upgraded without a restart. The fixture itself refuses
/// to write outside the dedicated sample branch.
pub fn seed_sample_fixture(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    schema::ensure_schema(conn)?;
    fixtures::ensure_sample_fixture(conn)
}

/// Builds the Axum router exposing the retail management HTTP handlers.
///
/// Handlers resolve the caller's branch/tenant from request headers and operate
/// against the shared database pool, so no application state is threaded through
/// the router.
pub fn configure() -> Router {
    use axum::routing::{get, put};

    Router::new()
        .route(
            "/api/retail/branches",
            get(mutations::list_branches).post(mutations::create_branch),
        )
        .route("/api/retail/branches/:id", put(mutations::update_branch))
        .route(
            "/api/retail/promotions",
            get(mutations::list_promotions).post(mutations::create_promotion),
        )
        .route("/api/retail/promotions/:id", put(mutations::update_promotion))
        .route(
            "/api/retail/suppliers",
            get(mutations::list_suppliers).post(mutations::create_supplier),
        )
        .route(
            "/api/retail/prices",
            get(prices::list_prices).post(prices::create_price),
        )
        .route(
            "/api/retail/movements",
            get(inventory::list_movements).post(inventory::create_movement),
        )
        .route(
            "/api/retail/reorders",
            get(inventory::list_reorders).post(inventory::create_reorder),
        )
        .route("/api/retail/reorders/:id", put(inventory::update_reorder))
        // #2955 — these two GETs were only present in the unmounted stub
        // router (src/retail/mod.rs), so the Retail app got a 404 on open.
        .route("/api/retail/stock", get(mutations::list_stock))
        .route("/api/retail/top-products", get(mutations::list_top_products))
        .route("/api/retail/orders-summary", get(mutations::orders_summary))
}

#[cfg(test)]
#[path = "catalog_tests.rs"]
mod catalog_tests;
