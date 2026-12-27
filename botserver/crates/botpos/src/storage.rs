use axum::http::StatusCode;
use diesel::RunQueryDsl;

use crate::db;

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS pos_products (
            id UUID PRIMARY KEY,
            sku TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            price NUMERIC(18,2) NOT NULL DEFAULT 0,
            stock BIGINT NOT NULL DEFAULT 0,
            category VARCHAR(100) NOT NULL DEFAULT 'general',
            active BOOLEAN NOT NULL DEFAULT true,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
        )",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    diesel::sql_query(
        "CREATE TABLE IF NOT EXISTS pos_orders (
            id UUID PRIMARY KEY,
            items JSONB NOT NULL,
            tax NUMERIC(18,2) NOT NULL DEFAULT 0,
            total NUMERIC(18,2) NOT NULL DEFAULT 0,
            status VARCHAR(30) NOT NULL DEFAULT 'created',
            payment_method VARCHAR(50) NOT NULL DEFAULT 'cash',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
        )",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    // #3528 — the register's recovery key. A confirmation whose response was
    // lost can be retried with the same key; the unique index lets the order
    // route return the recorded sale instead of charging a second time.
    diesel::sql_query(
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS tax NUMERIC(18,2) NOT NULL DEFAULT 0",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    diesel::sql_query(
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS client_reference TEXT",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    // #4439 — the register's stable link to a sellable Products item. The
    // column stays nullable so existing standalone register rows keep working;
    // when it is set the sale validates and consumes managed Products stock.
    diesel::sql_query(
        "ALTER TABLE pos_products ADD COLUMN IF NOT EXISTS product_id UUID",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    // SKUs are only unique inside one branch, matching the Products catalog
    // and the second-branch isolation required by the checkout integrity fix.
    diesel::sql_query(
        "ALTER TABLE pos_products DROP CONSTRAINT IF EXISTS pos_products_sku_key",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    diesel::sql_query(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_products_branch_sku
         ON pos_products (branch_id, sku)",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    // #4440 — a named POS sale links to the branch-scoped customer/account
    // and later hands off to XRM/Billing; a walk-in stays unassigned.
    for statement in [
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS currency VARCHAR(3) NOT NULL DEFAULT 'USD'",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS contact_id UUID",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS account_id UUID",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS settlement_status VARCHAR(30) NOT NULL DEFAULT 'method_recorded'",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS handoff_status VARCHAR(30) NOT NULL DEFAULT 'walk_in'",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS handoff_pending_step VARCHAR(30)",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS xrm_order_id UUID",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS invoice_id UUID",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS payment_id UUID",
        "ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS payment_reference TEXT",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_xrm_order ON pos_orders (branch_id, xrm_order_id) WHERE xrm_order_id IS NOT NULL",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_invoice ON pos_orders (branch_id, invoice_id) WHERE invoice_id IS NOT NULL",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_payment ON pos_orders (branch_id, payment_id) WHERE payment_id IS NOT NULL",
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_payment_ref ON pos_orders (branch_id, payment_reference) WHERE payment_reference IS NOT NULL",
    ] {
        diesel::sql_query(statement)
            .execute(&mut conn)
            .map_err(db::map_diesel_err)?;
    }
    diesel::sql_query(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_client_ref
         ON pos_orders (branch_id, client_reference)
         WHERE client_reference IS NOT NULL",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    // #4768 — deterministic sample-branch fixture (no-op for real tenants).
    crate::sample::ensure_sample_fixture(&mut conn).map_err(db::map_diesel_err)?;
    Ok(())
}