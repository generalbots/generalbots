//! Idempotent schema preparation for the retail app.
//!
//! `retail_branches`, `retail_promotions` and `retail_suppliers` come from the
//! consolidated migration, while stock, price lists, movements and reorders
//! are crate-owned tables. Running the same DDL before every read/write keeps
//! a fresh database and an upgraded database on one shape.

use diesel::prelude::*;
use uuid::Uuid;

/// Deterministic sample branch owned by `botsampledata::sample`.
/// Only this branch receives the demo fixture; real tenants are never seeded.
pub const SAMPLE_BRANCH_ID: Uuid = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0003);

const STATEMENTS: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS retail_branches (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        code TEXT NOT NULL DEFAULT '',
        name TEXT NOT NULL DEFAULT '',
        address TEXT NOT NULL DEFAULT '',
        manager TEXT NOT NULL DEFAULT '',
        stock_value NUMERIC(18,2) NOT NULL DEFAULT 0,
        status VARCHAR(30) NOT NULL DEFAULT 'active',
        pricing_rules JSONB NOT NULL DEFAULT '[]'::jsonb,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE INDEX IF NOT EXISTS idx_retail_branches_branch_id ON retail_branches(branch_id)",
    "CREATE TABLE IF NOT EXISTS retail_promotions (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        store_id UUID,
        name TEXT NOT NULL DEFAULT '',
        type TEXT NOT NULL DEFAULT '',
        discount TEXT NOT NULL DEFAULT '',
        valid_from DATE,
        valid_to DATE,
        status VARCHAR(30) NOT NULL DEFAULT 'active',
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "ALTER TABLE retail_promotions ADD COLUMN IF NOT EXISTS store_id UUID",
    "CREATE INDEX IF NOT EXISTS idx_retail_promotions_branch_id ON retail_promotions(branch_id)",
    "CREATE TABLE IF NOT EXISTS retail_suppliers (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        cnpj TEXT NOT NULL DEFAULT '',
        name TEXT NOT NULL DEFAULT '',
        contact TEXT NOT NULL DEFAULT '',
        email TEXT NOT NULL DEFAULT '',
        lead_time_days INTEGER NOT NULL DEFAULT 0,
        rating NUMERIC(3,2) NOT NULL DEFAULT 0,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE INDEX IF NOT EXISTS idx_retail_suppliers_branch_id ON retail_suppliers(branch_id)",
    "CREATE TABLE IF NOT EXISTS retail_product_stock (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        store_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        sku TEXT NOT NULL DEFAULT '',
        product TEXT NOT NULL DEFAULT '',
        category TEXT NOT NULL DEFAULT 'general',
        price NUMERIC(18,2) NOT NULL DEFAULT 0,
        on_hand BIGINT NOT NULL DEFAULT 0,
        reserved BIGINT NOT NULL DEFAULT 0,
        min_stock BIGINT NOT NULL DEFAULT 0,
        active BOOLEAN NOT NULL DEFAULT true,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE INDEX IF NOT EXISTS idx_retail_product_stock_branch_id ON retail_product_stock(branch_id)",
    "CREATE UNIQUE INDEX IF NOT EXISTS idx_retail_product_stock_scope ON retail_product_stock(branch_id, store_id, sku)",
    "CREATE TABLE IF NOT EXISTS retail_product_prices (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        store_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        sku TEXT NOT NULL DEFAULT '',
        product TEXT NOT NULL DEFAULT '',
        tier VARCHAR(30) NOT NULL DEFAULT 'Retail',
        price NUMERIC(18,2) NOT NULL DEFAULT 0,
        min_qty INTEGER NOT NULL DEFAULT 1,
        currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
        effective_from DATE NOT NULL DEFAULT CURRENT_DATE,
        effective_until DATE,
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "ALTER TABLE retail_product_prices ADD COLUMN IF NOT EXISTS product TEXT NOT NULL DEFAULT ''",
    "CREATE INDEX IF NOT EXISTS idx_retail_product_prices_branch_id ON retail_product_prices(branch_id)",
    "CREATE TABLE IF NOT EXISTS retail_stock_movements (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        store_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        sku TEXT NOT NULL DEFAULT '',
        product TEXT NOT NULL DEFAULT '',
        kind VARCHAR(30) NOT NULL DEFAULT 'Adjustment',
        delta BIGINT NOT NULL DEFAULT 0,
        reason TEXT NOT NULL DEFAULT '',
        reference TEXT NOT NULL DEFAULT '',
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE INDEX IF NOT EXISTS idx_retail_stock_movements_branch_id ON retail_stock_movements(branch_id)",
    "CREATE TABLE IF NOT EXISTS retail_reorders (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        store_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        supplier_id UUID,
        sku TEXT NOT NULL DEFAULT '',
        product TEXT NOT NULL DEFAULT '',
        quantity BIGINT NOT NULL DEFAULT 0,
        status VARCHAR(30) NOT NULL DEFAULT 'planned',
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE INDEX IF NOT EXISTS idx_retail_reorders_branch_id ON retail_reorders(branch_id)",
];

/// Creates/upgrades every table the retail handlers touch.
pub(crate) fn ensure_schema(conn: &mut PgConnection) -> Result<(), diesel::result::Error> {
    for statement in STATEMENTS {
        diesel::sql_query(*statement).execute(conn)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "schema_tests.rs"]
mod schema_tests;
