DROP INDEX IF EXISTS idx_sales_quotes_deal;
DROP INDEX IF EXISTS idx_sales_orders_deal;

ALTER TABLE sales_quotes DROP COLUMN IF EXISTS deal_id;
ALTER TABLE sales_quotes DROP COLUMN IF EXISTS contact_id;
ALTER TABLE sales_quotes DROP COLUMN IF EXISTS account_id;

ALTER TABLE sales_orders DROP COLUMN IF EXISTS deal_id;
ALTER TABLE sales_orders DROP COLUMN IF EXISTS contact_id;
ALTER TABLE sales_orders DROP COLUMN IF EXISTS account_id;
