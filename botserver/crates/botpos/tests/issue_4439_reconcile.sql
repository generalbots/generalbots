-- Run after the two-unit UI sale and its replays. Use the same branch_id
-- and run_id as issue_4439_branches.sql, plus the receipt's order_id.
\set ON_ERROR_STOP on
BEGIN;
SELECT set_config('gb.pos_test_branch', :'branch_id'::uuid::text, true),
       set_config('gb.pos_test_run', :'run_id'::uuid::text, true),
       set_config('gb.pos_test_order', :'order_id'::uuid::text, true);
DO $check$
DECLARE
    source uuid := current_setting('gb.pos_test_branch')::uuid;
    shadow uuid := current_setting('gb.pos_test_run')::uuid;
    sale uuid := current_setting('gb.pos_test_order')::uuid;
    shared_sku text := 'uat-4439-' || left(shadow::text, 8) || '-shared';
    item uuid := md5(shadow::text || 'finite')::uuid;
    control uuid := md5(shadow::text || 'control')::uuid;
    register uuid := md5(shadow::text || 'register' || source::text)::uuid;
    other_register uuid := md5(shadow::text || 'register' || shadow::text)::uuid;
BEGIN
    IF NOT EXISTS (
        SELECT FROM products p JOIN pos_products r ON r.product_id = p.id
        WHERE p.id = item AND r.id = register AND p.branch_id = source
          AND r.branch_id = source AND p.sku = shared_sku AND r.sku = shared_sku
          AND p.stock_quantity = 3 AND r.stock = 3
    ) THEN RAISE EXCEPTION 'Incorrect source stock or mapping'; END IF;

    IF NOT EXISTS (
        SELECT FROM products p JOIN pos_products r USING (branch_id, sku)
        WHERE p.id = control AND r.id = other_register AND p.branch_id = shadow
          AND p.sku = shared_sku AND p.stock_quantity = 5 AND r.stock = 5
          AND r.product_id IS NULL
    ) OR EXISTS (SELECT FROM inventory_movements WHERE product_id = control)
      OR EXISTS (SELECT FROM pos_orders WHERE branch_id = shadow)
    THEN RAISE EXCEPTION 'Control branch changed'; END IF;

    IF (SELECT count(*) FROM pos_orders WHERE branch_id = source
        AND items @> jsonb_build_array(jsonb_build_object('product_id', register))) <> 1
      OR (SELECT count(*) FROM inventory_movements WHERE product_id = item) <> 1
      OR NOT EXISTS (
        SELECT FROM pos_orders o JOIN inventory_movements m ON m.reference_id = o.id
        WHERE o.branch_id = source AND o.id = sale AND o.status = 'completed'
          AND o.items->0->>'product_id' = register::text AND o.items->0->>'quantity' = '2'
          AND o.total = 25 AND o.tax = 0 AND o.settlement_status = 'method_recorded'
          AND o.payment_id IS NULL AND o.invoice_id IS NULL AND o.xrm_order_id IS NULL
          AND m.product_id = item AND m.branch_id = source AND m.quantity = -2
          AND m.reference_type = 'pos_order' AND m.movement_type = 'sale'
    ) THEN RAISE EXCEPTION 'Order or movement mismatch'; END IF;
    RAISE NOTICE 'PASS: one order, one movement, source 3, same-SKU control 5';
END
$check$;
ROLLBACK;
