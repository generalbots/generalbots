-- Local full-run cleanup. Supply branch_id, run_id and the three observed
-- walk-in order IDs (order_id, race_id, unlimited_id). POS has no order DELETE.
\set ON_ERROR_STOP on
BEGIN;
CREATE TEMP TABLE pos_test_orders (id uuid PRIMARY KEY, product uuid, line uuid) ON COMMIT DROP;
INSERT INTO pos_test_orders VALUES
    (:'order_id', md5(:'run_id'||'finite')::uuid, md5(:'run_id'||'register'||:'branch_id')::uuid),
    (:'race_id', md5(:'run_id'||'race')::uuid, md5(:'run_id'||'race')::uuid),
    (:'unlimited_id', md5(:'run_id'||'unlimited')::uuid, md5(:'run_id'||'unlimited')::uuid);
SELECT set_config('gb.pos_test_branch', :'branch_id'::uuid::text, true),
       set_config('gb.pos_test_run', :'run_id'::uuid::text, true);
DO $cleanup$
DECLARE
    source uuid := current_setting('gb.pos_test_branch')::uuid;
    shadow uuid := current_setting('gb.pos_test_run')::uuid;
    tag text := 'uat-4439-' || left(shadow::text, 8);
    product_ids uuid[];
    removed integer;
BEGIN
    IF NOT EXISTS (SELECT FROM branches b JOIN branches s ON s.org_id=b.org_id
        WHERE b.id=source AND b.slug LIKE 'uat-%' AND s.id=shadow AND s.slug=tag)
    THEN RAISE EXCEPTION 'Not the isolated POS fixture'; END IF;

    SELECT array_agg(md5(shadow::text||label)::uuid) INTO product_ids
    FROM unnest(ARRAY['control','finite','inactive','stale','race','unlimited']) label;
    DELETE FROM pos_orders o USING pos_test_orders t
    WHERE o.id=t.id AND o.branch_id=source AND jsonb_array_length(o.items)=1
      AND o.items->0->>'product_id'=t.line::text AND o.handoff_status='walk_in'
      AND o.settlement_status='method_recorded' AND o.payment_id IS NULL
      AND o.xrm_order_id IS NULL AND o.invoice_id IS NULL;
    GET DIAGNOSTICS removed = ROW_COUNT;
    IF removed <> 3 THEN RAISE EXCEPTION 'Unexpected walk-in orders'; END IF;
    DELETE FROM inventory_movements m USING pos_test_orders t
    WHERE m.product_id=t.product AND m.reference_id=t.id AND m.branch_id=source
      AND m.reference_type='pos_order' AND m.movement_type='sale';
    GET DIAGNOSTICS removed = ROW_COUNT;
    IF removed <> 3 OR EXISTS (SELECT FROM inventory_movements WHERE product_id=ANY(product_ids))
    THEN RAISE EXCEPTION 'Unexpected movements'; END IF;
    DELETE FROM pos_products WHERE branch_id IN (source,shadow) AND sku=tag||'-shared'
      AND id=md5(shadow::text||'register'||branch_id::text)::uuid;
    GET DIAGNOSTICS removed = ROW_COUNT;
    IF removed <> 2 THEN RAISE EXCEPTION 'Unexpected register rows'; END IF;
    DELETE FROM products WHERE id=ANY(product_ids) AND branch_id IN (source,shadow)
      AND name LIKE tag||'-%';
    GET DIAGNOSTICS removed = ROW_COUNT;
    IF removed <> 6 THEN RAISE EXCEPTION 'Unexpected products'; END IF;
    DELETE FROM branches WHERE id=shadow AND slug=tag
      AND NOT EXISTS (SELECT FROM bots WHERE branch_id=shadow)
      AND NOT EXISTS (SELECT FROM pos_orders WHERE branch_id=shadow);
    IF NOT FOUND THEN RAISE EXCEPTION 'Control branch in use'; END IF;
    RAISE NOTICE 'Removed 3 walk-in orders, 3 movements, 2 register rows, 6 products and 1 control branch';
END
$cleanup$;
COMMIT;
