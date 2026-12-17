DROP INDEX IF EXISTS idx_pos_orders_payment_ref;
DROP INDEX IF EXISTS idx_pos_orders_payment;
DROP INDEX IF EXISTS idx_pos_orders_invoice;
DROP INDEX IF EXISTS idx_pos_orders_xrm_order;

ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS payment_reference;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS payment_id;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS invoice_id;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS xrm_order_id;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS handoff_pending_step;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS handoff_status;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS settlement_status;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS account_id;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS contact_id;
ALTER TABLE IF EXISTS pos_orders DROP COLUMN IF EXISTS currency;
