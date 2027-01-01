-- #4438 rollback: remove local POS lifecycle records and the order shift link.
DROP INDEX IF EXISTS idx_pos_orders_shift;
ALTER TABLE pos_orders DROP COLUMN IF EXISTS shift_id;
DROP TABLE IF EXISTS pos_shifts;
DROP TABLE IF EXISTS pos_order_reversals;
DROP TABLE IF EXISTS pos_order_returns;
