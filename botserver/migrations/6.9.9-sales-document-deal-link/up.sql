-- #3077 — a quote/order raised from a won deal must stay linked to it, so the
-- sales list and the billing comparison can be traced back to one record
-- instead of matching on a free-text customer name.
--
-- The sales tables are created lazily by botsales on first use, so a fresh
-- database reaches this migration before either table exists. Create the base
-- shape first; botsales' own CREATE TABLE IF NOT EXISTS then becomes a no-op.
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

ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS deal_id UUID;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS contact_id UUID;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS account_id UUID;

CREATE INDEX IF NOT EXISTS idx_sales_quotes_deal ON sales_quotes (deal_id);
CREATE INDEX IF NOT EXISTS idx_sales_orders_deal ON sales_orders (deal_id);
