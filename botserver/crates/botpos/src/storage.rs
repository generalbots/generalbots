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
    diesel::sql_query(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_client_ref
         ON pos_orders (branch_id, client_reference)
         WHERE client_reference IS NOT NULL",
    )
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(())
}