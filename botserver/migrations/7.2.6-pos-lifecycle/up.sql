-- #4438 POS lifecycle: branch-scoped return, reversal and shift-close records
-- plus an explicit trace. These tables record local POS lifecycle actions and
-- their honest boundaries. They never mark a payment settled, change
-- billing_invoices.amount_paid, post a bank credit or issue a fiscal receipt.

CREATE TABLE IF NOT EXISTS pos_order_returns (
    id UUID PRIMARY KEY,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    order_id UUID NOT NULL,
    client_reference TEXT,
    reason TEXT NOT NULL DEFAULT '',
    items JSONB NOT NULL DEFAULT '[]',
    total NUMERIC(18,2) NOT NULL DEFAULT 0,
    status VARCHAR(30) NOT NULL DEFAULT 'recorded',
    settlement_boundary VARCHAR(60) NOT NULL DEFAULT 'local_only_not_posted_to_billing',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_order_returns_client_ref
    ON pos_order_returns (branch_id, client_reference)
    WHERE client_reference IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_pos_order_returns_order
    ON pos_order_returns (branch_id, order_id, created_at);

CREATE TABLE IF NOT EXISTS pos_order_reversals (
    id UUID PRIMARY KEY,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    order_id UUID NOT NULL,
    client_reference TEXT,
    reason TEXT NOT NULL DEFAULT '',
    amount NUMERIC(18,2) NOT NULL DEFAULT 0,
    payment_method VARCHAR(50) NOT NULL DEFAULT 'cash',
    status VARCHAR(30) NOT NULL DEFAULT 'recorded',
    settlement_boundary VARCHAR(60) NOT NULL DEFAULT 'provider_not_connected',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_order_reversals_client_ref
    ON pos_order_reversals (branch_id, client_reference)
    WHERE client_reference IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_order_reversals_order
    ON pos_order_reversals (branch_id, order_id);

CREATE TABLE IF NOT EXISTS pos_shifts (
    id UUID PRIMARY KEY,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    client_reference TEXT,
    opened_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    closed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    opening_amount NUMERIC(18,2) NOT NULL DEFAULT 0,
    counted_cash NUMERIC(18,2),
    totals JSONB NOT NULL DEFAULT '{}',
    status VARCHAR(30) NOT NULL DEFAULT 'closed',
    settlement_boundary VARCHAR(60) NOT NULL DEFAULT 'summary_only_no_bank_or_fiscal_posting',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_pos_shifts_client_ref
    ON pos_shifts (branch_id, client_reference)
    WHERE client_reference IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_pos_shifts_branch_closed
    ON pos_shifts (branch_id, closed_at DESC);

ALTER TABLE pos_orders ADD COLUMN IF NOT EXISTS shift_id UUID;
CREATE INDEX IF NOT EXISTS idx_pos_orders_shift
    ON pos_orders (branch_id, shift_id)
    WHERE shift_id IS NOT NULL;
