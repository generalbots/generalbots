-- #4440 — link a saved POS sale to the existing XRM order and Billing
-- invoice/receipt contracts. Walk-in rows keep every link column NULL and are
-- never invoiced. The lazy schema in botpos/src/storage.rs carries the same
-- columns for first-use creation before migrations run.

CREATE TABLE IF NOT EXISTS pos_orders (
    id UUID PRIMARY KEY,
    items JSONB NOT NULL,
    tax NUMERIC(18,2) NOT NULL DEFAULT 0,
    total NUMERIC(18,2) NOT NULL DEFAULT 0,
    status VARCHAR(30) NOT NULL DEFAULT 'created',
    payment_method VARCHAR(50) NOT NULL DEFAULT 'cash',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    client_reference TEXT
);

ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS tax NUMERIC(18,2) NOT NULL DEFAULT 0;
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS client_reference TEXT;
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS currency VARCHAR(3) NOT NULL DEFAULT 'USD';
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS contact_id UUID;
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS account_id UUID;
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS settlement_status VARCHAR(30) NOT NULL DEFAULT 'method_recorded';
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS handoff_status VARCHAR(30) NOT NULL DEFAULT 'walk_in';
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS handoff_pending_step VARCHAR(30);
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS xrm_order_id UUID;
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS invoice_id UUID;
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS payment_id UUID;
ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS payment_reference TEXT;

CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_client_ref
    ON pos_orders (branch_id, client_reference)
    WHERE client_reference IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_xrm_order
    ON pos_orders (branch_id, xrm_order_id)
    WHERE xrm_order_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_invoice
    ON pos_orders (branch_id, invoice_id)
    WHERE invoice_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_payment
    ON pos_orders (branch_id, payment_id)
    WHERE payment_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_orders_payment_ref
    ON pos_orders (branch_id, payment_reference)
    WHERE payment_reference IS NOT NULL;
