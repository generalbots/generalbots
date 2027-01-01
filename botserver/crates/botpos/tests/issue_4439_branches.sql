-- Local Botcheck only. Pass fresh run_id and the isolated UAT branch_id
-- to psql. Both tills stay in the original workspace. The newer branch
-- owns an independent copy of the SKU and has no user/session bindings.
\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('gb.pos_test_branch', :'branch_id'::uuid::text, true),
       set_config('gb.pos_test_run', :'run_id'::uuid::text, true);
DO $fixture$
DECLARE
    source uuid := current_setting('gb.pos_test_branch')::uuid;
    shadow uuid := current_setting('gb.pos_test_run')::uuid;
    tag text := 'uat-4439-' || left(shadow::text, 8);
    org uuid;
    tenant uuid;
    bot uuid;
BEGIN
    SELECT b.org_id, b.tenant_id, t.id INTO STRICT org, tenant, bot
    FROM branches b JOIN organizations o ON o.org_id = b.org_id AND o.tenant_id = b.tenant_id
    JOIN tenants n ON n.id = b.tenant_id
    JOIN bots t ON t.branch_id = b.id AND t.org_id = b.org_id
    WHERE b.id = source AND b.is_active AND b.slug LIKE 'uat-%'
      AND b.slug = o.slug AND o.slug = n.slug AND b.created_at < now()
      AND EXISTS (SELECT FROM sample_data_runs r WHERE r.branch_id = b.id
                  AND r.marker = 'gb-sample' AND r.status = 'enabled');
    INSERT INTO branches (id, org_id, tenant_id, slug, name, is_active)
    VALUES (shadow, org, tenant, tag, tag, true);
    INSERT INTO products (id, branch_id, org_id, bot_id, sku, name, price, tax_rate,
                          stock_quantity, is_active, product_type)
    SELECT md5(shadow::text || label)::uuid, branch, org,
           CASE WHEN branch = source THEN bot END, tag || '-' || sku, tag || '-' || label,
           price, 0, stock, enabled, 'physical'
    FROM (VALUES
        (source, 'finite', 'shared', 12.50, 5, true),
        (shadow, 'control', 'shared', 12.50, 5, true),
        (source, 'race', 'race', 2.00, 1, true),
        (source, 'stale', 'stale', 12.50, 5, true),
        (source, 'inactive', 'inactive', 7.00, 5, false),
        (source, 'unlimited', 'unlimited', 5.00, -1, true)
    ) fixture(branch, label, sku, price, stock, enabled);
    -- Leave product_id unset to exercise exact, branch-scoped first-sale mapping.
    INSERT INTO pos_products (id, branch_id, sku, name, price, stock, active)
    SELECT md5(shadow::text || 'register' || branch_id::text)::uuid,
           branch_id, sku, name, price, stock_quantity, true
    FROM products WHERE sku = tag || '-shared' AND branch_id IN (source, shadow);
END
$fixture$;
COMMIT;
