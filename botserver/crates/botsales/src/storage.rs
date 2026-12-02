//! Lazy schema for the sales tables.
//!
//! The tables are created on first use (the desktop edition and a fresh drive
//! reach a handler before any migration ran). Every `CREATE TABLE` here must
//! therefore carry the same columns the handlers bind, and the `ALTER TABLE …
//! ADD COLUMN IF NOT EXISTS` lines upgrade a database whose tables were created
//! by an older revision — a `CREATE TABLE IF NOT EXISTS` alone silently leaves
//! the insert binding columns that do not exist.

use axum::http::StatusCode;
use diesel::RunQueryDsl;

use crate::db;

fn schema_statements() -> Vec<&'static str> {
    vec![
        "CREATE TABLE IF NOT EXISTS sales_deals (
            id UUID PRIMARY KEY, title TEXT NOT NULL, contact_id UUID NOT NULL DEFAULT gen_random_uuid(),
            value NUMERIC(18,2) NOT NULL DEFAULT 0, stage VARCHAR(50) NOT NULL DEFAULT 'lead',
            status VARCHAR(30) NOT NULL DEFAULT 'open', probability NUMERIC(5,2) NOT NULL DEFAULT 0,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(), closed_at TIMESTAMPTZ,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS sales_contacts (
            id UUID PRIMARY KEY, name TEXT NOT NULL, email TEXT NOT NULL DEFAULT '',
            phone TEXT NOT NULL DEFAULT '', company TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS sales_activities (
            id UUID PRIMARY KEY, deal_id UUID NOT NULL, kind VARCHAR(50) NOT NULL DEFAULT 'call',
            description TEXT NOT NULL DEFAULT '', activity_date DATE NOT NULL DEFAULT CURRENT_DATE,
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS sales_leads (
            id UUID PRIMARY KEY, name TEXT NOT NULL DEFAULT '', company TEXT NOT NULL DEFAULT '',
            source TEXT NOT NULL DEFAULT '', score INTEGER NOT NULL DEFAULT 50,
            status VARCHAR(30) NOT NULL DEFAULT 'new', owner TEXT NOT NULL DEFAULT '',
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS sales_quotes (
            id UUID PRIMARY KEY, quote_number TEXT NOT NULL DEFAULT '', title TEXT NOT NULL DEFAULT '',
            customer TEXT NOT NULL DEFAULT '', amount NUMERIC(18,2) NOT NULL DEFAULT 0,
            currency VARCHAR(3) NOT NULL DEFAULT 'USD', tax_rate NUMERIC(5,2) NOT NULL DEFAULT 0,
            product_id UUID, valid_until DATE, status VARCHAR(30) NOT NULL DEFAULT 'draft',
            deal_id UUID, contact_id UUID, account_id UUID,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "CREATE TABLE IF NOT EXISTS sales_orders (
            id UUID PRIMARY KEY, order_number TEXT NOT NULL DEFAULT '', customer TEXT NOT NULL DEFAULT '',
            items INTEGER NOT NULL DEFAULT 0, total NUMERIC(18,2) NOT NULL DEFAULT 0,
            currency VARCHAR(3) NOT NULL DEFAULT 'USD', tax_rate NUMERIC(5,2) NOT NULL DEFAULT 0,
            product_id UUID, status VARCHAR(30) NOT NULL DEFAULT 'pending',
            delivery TEXT NOT NULL DEFAULT '', deal_id UUID, contact_id UUID, account_id UUID,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000')",
        "ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS deal_id UUID",
        "ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS contact_id UUID",
        "ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS account_id UUID",
        "ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS currency VARCHAR(3) NOT NULL DEFAULT 'USD'",
        "ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS tax_rate NUMERIC(5,2) NOT NULL DEFAULT 0",
        "ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS product_id UUID",
        "ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS deal_id UUID",
        "ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS contact_id UUID",
        "ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS account_id UUID",
        "ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS currency VARCHAR(3) NOT NULL DEFAULT 'USD'",
        "ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS tax_rate NUMERIC(5,2) NOT NULL DEFAULT 0",
        "ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS product_id UUID",
        // #3077 — one invoice per reconciliation key: the deal when the document
        // carries one, the document itself otherwise. Concurrent approvals race
        // on this primary key instead of both creating an invoice.
        "CREATE TABLE IF NOT EXISTS sales_billing_links (
            branch_id UUID NOT NULL,
            deal_key UUID NOT NULL,
            deal_id UUID,
            document_kind VARCHAR(10) NOT NULL,
            document_id UUID NOT NULL,
            invoice_id UUID NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
            PRIMARY KEY (branch_id, deal_key))",
        "CREATE INDEX IF NOT EXISTS idx_sales_billing_links_invoice ON sales_billing_links (invoice_id)",
        "CREATE INDEX IF NOT EXISTS idx_sales_quotes_deal ON sales_quotes (deal_id)",
        "CREATE INDEX IF NOT EXISTS idx_sales_orders_deal ON sales_orders (deal_id)",
    ]
}

pub fn ensure_schema_sync() -> Result<(), (StatusCode, String)> {
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    for sql in schema_statements() {
        diesel::sql_query(sql)
            .execute(&mut conn)
            .map_err(db::map_diesel_err)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_every_document_column_the_handlers_bind_is_created() {
        let statements = schema_statements().join("\n");
        for column in ["deal_id", "contact_id", "account_id", "currency", "tax_rate", "product_id"] {
            assert!(
                statements.contains(&format!("ADD COLUMN IF NOT EXISTS {column}")),
                "the lazy schema must upgrade {column} on an existing table"
            );
        }
        assert!(statements.contains("sales_billing_links"));
    }
}
