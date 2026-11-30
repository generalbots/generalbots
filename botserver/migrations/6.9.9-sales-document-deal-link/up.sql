-- #3077 — a quote/order raised from a won deal must stay linked to it, so the
-- sales list and the billing comparison can be traced back to one record
-- instead of matching on a free-text customer name.
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS deal_id UUID;
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS contact_id UUID;
ALTER TABLE sales_quotes ADD COLUMN IF NOT EXISTS account_id UUID;

ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS deal_id UUID;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS contact_id UUID;
ALTER TABLE sales_orders ADD COLUMN IF NOT EXISTS account_id UUID;

CREATE INDEX IF NOT EXISTS idx_sales_quotes_deal ON sales_quotes (deal_id);
CREATE INDEX IF NOT EXISTS idx_sales_orders_deal ON sales_orders (deal_id);
