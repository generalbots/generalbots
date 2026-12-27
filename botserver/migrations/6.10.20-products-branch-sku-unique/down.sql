DROP INDEX IF EXISTS idx_products_branch_sku;
CREATE UNIQUE INDEX IF NOT EXISTS idx_products_org_sku
    ON products (org_id, sku)
    WHERE sku IS NOT NULL;
