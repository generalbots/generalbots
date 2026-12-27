//! Deterministic, idempotent sample fixture for the Retail app MVP (#4772).
//!
//! Only the dedicated sample branch receives these rows. Every insert uses a
//! fixed UUID and `ON CONFLICT DO NOTHING`, so rerunning never duplicates rows
//! and a real tenant is never populated. Values are synthetic, user-facing
//! texts stay in the locale catalogs, and no secrets or real PII are stored.

use diesel::prelude::*;
use diesel::sql_types::{Bool, Integer, Nullable, Numeric, Text, Uuid as SqlUuid};
use rust_decimal::Decimal;
use serde_json::json;
use uuid::Uuid;

use crate::schema::SAMPLE_BRANCH_ID;

const BR_DOWNTOWN_ID: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0101);
const BR_MALL_ID: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0102);

pub(crate) const STOCK_TSHIRT_DOWNTOWN: Uuid =
    Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0201);
pub(crate) const STOCK_MUG_DOWNTOWN: Uuid =
    Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0202);
const STOCK_TSHIRT_MALL: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0203);
const STOCK_MUG_MALL: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0204);

const PRICE_TSHIRT_DOWNTOWN_RETAIL: Uuid =
    Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0301);
const PRICE_TSHIRT_DOWNTOWN_WHOLESALE: Uuid =
    Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0302);
const PRICE_MUG_MALL_RETAIL: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0303);

const PROMO_ACTIVE_ID: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0401);
const PROMO_EXPIRED_ID: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0402);

const SUPPLIER_ID: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0501);

pub(crate) const MOVEMENT_INBOUND_ID: Uuid =
    Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0601);
const MOVEMENT_OUTBOUND_ID: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0602);

const REORDER_LOW_ID: Uuid = Uuid::from_u128(0x4772_0000_0000_0000_0000_0000_0000_0701);

pub(crate) struct BranchFixture {
    pub id: Uuid,
    pub code: &'static str,
    pub name: &'static str,
    pub address: &'static str,
    pub manager: &'static str,
    pub stock_cents: i64,
    pub pricing_rules: serde_json::Value,
}

pub(crate) struct StockFixture {
    pub id: Uuid,
    pub store_id: Uuid,
    pub sku: &'static str,
    pub product: &'static str,
    pub category: &'static str,
    pub price_cents: i64,
    pub on_hand: i64,
    pub reserved: i64,
    pub min_stock: i64,
}

pub(crate) struct MovementFixture {
    pub id: Uuid,
    pub store_id: Uuid,
    pub sku: &'static str,
    pub product: &'static str,
    pub kind: &'static str,
    pub delta: i64,
    pub reason: &'static str,
    pub reference: &'static str,
}

pub(crate) fn branches() -> Vec<BranchFixture> {
    vec![
        BranchFixture {
            id: BR_DOWNTOWN_ID,
            code: "BR-01",
            name: "Downtown",
            address: "100 Sample Street",
            manager: "Sample Manager",
            stock_cents: 1_850_000,
            pricing_rules: json!([
                {"name": "Downtown retail margin", "margin": 25, "min_margin": 10, "markup": 1.3}
            ]),
        },
        BranchFixture {
            id: BR_MALL_ID,
            code: "BR-02",
            name: "Mall",
            address: "200 Sample Avenue",
            manager: "Sample Manager",
            stock_cents: 720_000,
            pricing_rules: json!([
                {"name": "Mall standard margin", "margin": 30, "min_margin": 12, "markup": 1.45}
            ]),
        },
    ]
}

pub(crate) fn stock() -> Vec<StockFixture> {
    vec![
        StockFixture {
            id: STOCK_TSHIRT_DOWNTOWN,
            store_id: BR_DOWNTOWN_ID,
            sku: "SKU-TSHIRT",
            product: "Sample T-Shirt",
            category: "apparel",
            price_cents: 4990,
            on_hand: 40,
            reserved: 5,
            min_stock: 10,
        },
        StockFixture {
            id: STOCK_MUG_DOWNTOWN,
            store_id: BR_DOWNTOWN_ID,
            sku: "SKU-MUG",
            product: "Sample Ceramic Mug",
            category: "home",
            price_cents: 2490,
            on_hand: 3,
            reserved: 0,
            min_stock: 5,
        },
        StockFixture {
            id: STOCK_TSHIRT_MALL,
            store_id: BR_MALL_ID,
            sku: "SKU-TSHIRT",
            product: "Sample T-Shirt",
            category: "apparel",
            price_cents: 4990,
            on_hand: 22,
            reserved: 2,
            min_stock: 8,
        },
        StockFixture {
            id: STOCK_MUG_MALL,
            store_id: BR_MALL_ID,
            sku: "SKU-MUG",
            product: "Sample Ceramic Mug",
            category: "home",
            price_cents: 2490,
            on_hand: 12,
            reserved: 0,
            min_stock: 5,
        },
    ]
}

#[cfg(test)]
pub(crate) fn low_stock_ids() -> Vec<Uuid> {
    stock()
        .into_iter()
        .filter(|row| row.on_hand - row.reserved <= row.min_stock)
        .map(|row| row.id)
        .collect()
}

pub(crate) struct PriceFixture {
    pub id: Uuid,
    pub store_id: Uuid,
    pub sku: &'static str,
    pub product: &'static str,
    pub tier: &'static str,
    pub price_cents: i64,
    pub min_qty: i32,
}

pub(crate) fn prices() -> Vec<PriceFixture> {
    vec![
        PriceFixture {
            id: PRICE_TSHIRT_DOWNTOWN_RETAIL, store_id: BR_DOWNTOWN_ID, sku: "SKU-TSHIRT",
            product: "Sample T-Shirt", tier: "Retail", price_cents: 4990, min_qty: 1,
        },
        PriceFixture {
            id: PRICE_TSHIRT_DOWNTOWN_WHOLESALE, store_id: BR_DOWNTOWN_ID, sku: "SKU-TSHIRT",
            product: "Sample T-Shirt", tier: "Wholesale", price_cents: 4200, min_qty: 10,
        },
        PriceFixture {
            id: PRICE_MUG_MALL_RETAIL, store_id: BR_MALL_ID, sku: "SKU-MUG",
            product: "Sample Ceramic Mug", tier: "Retail", price_cents: 2490, min_qty: 1,
        },
    ]
}

pub(crate) fn movements() -> Vec<MovementFixture> {
    vec![
        MovementFixture {
            id: MOVEMENT_INBOUND_ID,
            store_id: BR_DOWNTOWN_ID,
            sku: "SKU-TSHIRT",
            product: "Sample T-Shirt",
            kind: "Inbound",
            delta: 45,
            reason: "Purchase order received",
            reference: "PO-SAMPLE-001",
        },
        MovementFixture {
            id: MOVEMENT_OUTBOUND_ID,
            store_id: BR_DOWNTOWN_ID,
            sku: "SKU-TSHIRT",
            product: "Sample T-Shirt",
            kind: "Outbound",
            delta: -5,
            reason: "Sample sale",
            reference: "SALE-SAMPLE-001",
        },
    ]
}

fn decimal(cents: i64) -> Decimal {
    Decimal::new(cents, 2)
}

fn sample_branch_exists(conn: &mut PgConnection) -> Result<bool, diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct BoolRow {
        #[diesel(sql_type = Bool)]
        present: bool,
    }
    let table: BoolRow =
        diesel::sql_query("SELECT to_regclass('branches') IS NOT NULL AS present")
            .get_result(conn)?;
    if !table.present {
        return Ok(false);
    }
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let row: CountRow =
        diesel::sql_query("SELECT COUNT(*)::bigint AS n FROM branches WHERE id = $1")
            .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
            .get_result(conn)?;
    Ok(row.n > 0)
}

fn fixture_present(conn: &mut PgConnection) -> Result<bool, diesel::result::Error> {
    #[derive(diesel::QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS n FROM retail_reorders WHERE id = $1",
    )
    .bind::<SqlUuid, _>(REORDER_LOW_ID)
    .get_result(conn)?;
    Ok(row.n > 0)
}

/// Inserts the deterministic fixture once when the sample branch exists.
pub(crate) fn ensure_sample_fixture(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    if !sample_branch_exists(conn)? || fixture_present(conn)? {
        return Ok(());
    }
    for branch in branches() {
        diesel::sql_query(
            "INSERT INTO retail_branches
                (id, branch_id, code, name, address, manager, stock_value, status, pricing_rules)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'active', $8)
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(branch.id)
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .bind::<Text, _>(branch.code)
        .bind::<Text, _>(branch.name)
        .bind::<Text, _>(branch.address)
        .bind::<Text, _>(branch.manager)
        .bind::<Numeric, _>(decimal(branch.stock_cents))
        .bind::<diesel::sql_types::Jsonb, _>(&branch.pricing_rules)
        .execute(conn)?;
    }
    for row in stock() {
        diesel::sql_query(
            "INSERT INTO retail_product_stock
                (id, branch_id, store_id, sku, product, category, price, on_hand, reserved, min_stock, active)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, true)
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(row.id)
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .bind::<SqlUuid, _>(row.store_id)
        .bind::<Text, _>(row.sku)
        .bind::<Text, _>(row.product)
        .bind::<Text, _>(row.category)
        .bind::<Numeric, _>(decimal(row.price_cents))
        .bind::<diesel::sql_types::BigInt, _>(row.on_hand)
        .bind::<diesel::sql_types::BigInt, _>(row.reserved)
        .bind::<diesel::sql_types::BigInt, _>(row.min_stock)
        .execute(conn)?;
    }
    for price in prices() {
        diesel::sql_query(
            "INSERT INTO retail_product_prices
                (id, branch_id, store_id, sku, product, tier, price, min_qty, currency, effective_from)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'BRL', CURRENT_DATE - 30)
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(price.id)
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .bind::<SqlUuid, _>(price.store_id)
        .bind::<Text, _>(price.sku)
        .bind::<Text, _>(price.product)
        .bind::<Text, _>(price.tier)
        .bind::<Numeric, _>(decimal(price.price_cents))
        .bind::<Integer, _>(price.min_qty)
        .execute(conn)?;
    }
    diesel::sql_query(
        "INSERT INTO retail_promotions
            (id, branch_id, store_id, name, type, discount, valid_from, valid_to, status)
         VALUES
            ($1, $2, NULL, 'Summer Sale', 'percent', '10', CURRENT_DATE - 7, CURRENT_DATE + 30, 'active'),
            ($3, $2, $4, 'Winter Clearance', 'fixed', '20', CURRENT_DATE - 60, CURRENT_DATE - 30, 'expired')
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(PROMO_ACTIVE_ID)
    .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
    .bind::<SqlUuid, _>(PROMO_EXPIRED_ID)
    .bind::<Nullable<SqlUuid>, _>(Some(BR_MALL_ID))
    .execute(conn)?;
    diesel::sql_query(
        "INSERT INTO retail_suppliers
            (id, branch_id, cnpj, name, contact, email, lead_time_days, rating)
         VALUES ($1, $2, '00000000000191', 'Sample Supplier', 'Sample Contact',
                 'supplier@sample.invalid', 5, 4.50)
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(SUPPLIER_ID)
    .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
    .execute(conn)?;
    for movement in movements() {
        diesel::sql_query(
            "INSERT INTO retail_stock_movements
                (id, branch_id, store_id, sku, product, kind, delta, reason, reference, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, NOW() - INTERVAL '2 days')
             ON CONFLICT DO NOTHING",
        )
        .bind::<SqlUuid, _>(movement.id)
        .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
        .bind::<SqlUuid, _>(movement.store_id)
        .bind::<Text, _>(movement.sku)
        .bind::<Text, _>(movement.product)
        .bind::<Text, _>(movement.kind)
        .bind::<diesel::sql_types::BigInt, _>(movement.delta)
        .bind::<Text, _>(movement.reason)
        .bind::<Text, _>(movement.reference)
        .execute(conn)?;
    }
    diesel::sql_query(
        "INSERT INTO retail_reorders
            (id, branch_id, store_id, supplier_id, sku, product, quantity, status)
         VALUES ($1, $2, $3, $4, 'SKU-MUG', 'Sample Ceramic Mug', 24, 'planned')
         ON CONFLICT DO NOTHING",
    )
    .bind::<SqlUuid, _>(REORDER_LOW_ID)
    .bind::<SqlUuid, _>(SAMPLE_BRANCH_ID)
    .bind::<SqlUuid, _>(BR_DOWNTOWN_ID)
    .bind::<Nullable<SqlUuid>, _>(Some(SUPPLIER_ID))
    .execute(conn)?;
    Ok(())
}

#[cfg(test)]
#[path = "fixtures_tests.rs"]
mod fixtures_tests;
