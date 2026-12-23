-- #4439 — a retail catalog SKU is unique inside one branch, not across the
-- whole organization. The 6.0.10 index `idx_products_org_sku` still enforces
-- UNIQUE (org_id, sku), which blocks the same SKU in a second branch of the
-- same organization (the branch-isolation acceptance fixture) and disagrees
-- with `pos_products`' branch-scoped index installed by botpos ensure_schema_sync.
-- Products rows are already branch-scoped (`branch_id` NOT NULL since 6.5.23),
-- so replace the legacy org-wide uniqueness with branch-scoped uniqueness.
DROP INDEX IF EXISTS idx_products_org_sku;
ALTER TABLE products DROP CONSTRAINT IF EXISTS products_org_id_sku_key;

DO $$
DECLARE con record;
BEGIN
    FOR con IN
        SELECT c.conname
        FROM pg_constraint c
        WHERE c.conrelid = 'products'::regclass
          AND c.contype = 'u'
          AND (
              SELECT array_agg(a.attname::text ORDER BY a.attname::text)
              FROM pg_attribute a
              WHERE a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
            ) = ARRAY['org_id', 'sku']::text[]
    LOOP
        EXECUTE format('ALTER TABLE products DROP CONSTRAINT %I', con.conname);
    END LOOP;
END $$;

DROP INDEX IF EXISTS products_org_id_sku_key;

CREATE UNIQUE INDEX IF NOT EXISTS idx_products_branch_sku
    ON products (branch_id, sku)
    WHERE sku IS NOT NULL;
