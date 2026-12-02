DROP INDEX IF EXISTS idx_sales_orders_deal;
DROP INDEX IF EXISTS idx_sales_quotes_deal;
DROP INDEX IF EXISTS idx_sales_billing_links_invoice;

DROP TABLE IF EXISTS sales_billing_links;

ALTER TABLE sales_orders DROP COLUMN IF EXISTS product_id;
ALTER TABLE sales_orders DROP COLUMN IF EXISTS tax_rate;
ALTER TABLE sales_orders DROP COLUMN IF EXISTS currency;

ALTER TABLE sales_quotes DROP COLUMN IF EXISTS product_id;
ALTER TABLE sales_quotes DROP COLUMN IF EXISTS tax_rate;
ALTER TABLE sales_quotes DROP COLUMN IF EXISTS currency;
