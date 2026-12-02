-- #3077 — quote/order → billing reconciliation.
--
-- The sales documents gained the values an invoice must inherit (currency,
-- tax rate, catalog product) and the link table that makes invoice creation
-- idempotent: one invoice per deal (or per document when the document carries
-- no deal). The background is in botsales/src/storage.rs and reconcile.rs.
--
-- The tables are created lazily by botsales on first use, so a fresh database
-- may reach this migration before either table exists. Create the base shape
-- first; botsales' own CREATE TABLE IF NOT EXISTS then becomes a no-op.

CREATE TABLE IF NOT EXISTS sales_quotes (
    id UUID PRIMARY KEY,
    quote_number TEXT NOT NULL DEFAULT '',
    title TEXT NOT NULL DEFAULT '',
    customer TEXT NOT NULL DEFAULT '',
    amount NUMERIC(18,2) NOT NULL DEFAULT 0,
    valid_until DATE,
    status VARCHAR(30) NOT NULL DEFAULT 'draft',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
);

CREATE TABLE IF NOT EXISTS sales_orders (
    id UUID PRIMARY KEY,
    order_number TEXT NOT NULL DEFAULT '',
    customer TEXT NOT NULL DEFAULT '',
    items INTEGER NOT NULL DEFAULT 0,
    total NUMERIC(18,2) NOT NULL DEFAULT 0,
    status VARCHAR(30) NOT NULL DEFAULT 'pending',
    delivery TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'
);

ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS deal_id UUID;
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS contact_id UUID;
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS account_id UUID;
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS currency VARCHAR(3) NOT NULL DEFAULT 'USD';
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS tax_rate NUMERIC(5,2) NOT NULL DEFAULT 0;
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS product_id UUID;

ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS deal_id UUID;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS contact_id UUID;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS account_id UUID;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS currency VARCHAR(3) NOT NULL DEFAULT 'USD';
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS tax_rate NUMERIC(5,2) NOT NULL DEFAULT 0;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS product_id UUID;

CREATE TABLE IF NOT EXISTS sales_billing_links (
    branch_id UUID NOT NULL,
    deal_key UUID NOT NULL,
    deal_id UUID,
    document_kind VARCHAR(10) NOT NULL,
    document_id UUID NOT NULL,
    invoice_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (branch_id, deal_key)
);

CREATE INDEX IF NOT EXISTS idx_sales_billing_links_invoice ON sales_billing_links (invoice_id);
CREATE INDEX IF NOT EXISTS idx_sales_quotes_deal ON sales_quotes (deal_id);
CREATE INDEX IF NOT EXISTS idx_sales_orders_deal ON sales_orders (deal_id);
