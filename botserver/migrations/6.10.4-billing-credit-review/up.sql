-- #4389 Billing credit review: reviewer decisions, idempotency and
-- correction discrepancies for imported bank credits.
--
-- Existing invoice/payment/allocation rows are preserved. Credit allocations
-- use the existing billing_payment_allocations table (source_type =
-- 'bank_credit'), so the source uniqueness index already prevents a second
-- posting for the same imported credit.
--
-- Rollback: run down.sql. It drops only the two review/discrepancy tables;
-- confirmed payments, invoices, allocations and reversals remain intact.

CREATE TABLE IF NOT EXISTS billing_credit_reviews (
    id UUID PRIMARY KEY,
    branch_id UUID NOT NULL,
    invoice_id UUID NOT NULL,
    credit_id UUID NOT NULL,
    action VARCHAR(30) NOT NULL,
    reviewer TEXT NOT NULL,
    reason TEXT,
    idempotency_key TEXT NOT NULL,
    request_fingerprint TEXT NOT NULL,
    before_due NUMERIC(15,2) NOT NULL DEFAULT 0,
    after_due NUMERIC(15,2) NOT NULL DEFAULT 0,
    allocation_id UUID,
    payment_id UUID,
    response JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_credit_reviews_key
    ON billing_credit_reviews (branch_id, idempotency_key);
CREATE INDEX IF NOT EXISTS idx_billing_credit_reviews_invoice
    ON billing_credit_reviews (branch_id, invoice_id, created_at);
CREATE INDEX IF NOT EXISTS idx_billing_credit_reviews_credit
    ON billing_credit_reviews (branch_id, credit_id, created_at);

CREATE TABLE IF NOT EXISTS billing_credit_discrepancies (
    id UUID PRIMARY KEY,
    branch_id UUID NOT NULL,
    allocation_id UUID NOT NULL,
    credit_id UUID NOT NULL,
    invoice_id UUID,
    reason TEXT NOT NULL,
    original_amount NUMERIC(15,2) NOT NULL,
    corrected_amount NUMERIC(15,2),
    corrected_status VARCHAR(20),
    raised_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    resolved BOOLEAN NOT NULL DEFAULT FALSE,
    resolution TEXT,
    resolved_by TEXT,
    resolved_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_credit_discrepancies_open
    ON billing_credit_discrepancies (branch_id, allocation_id)
    WHERE resolved = FALSE;
CREATE INDEX IF NOT EXISTS idx_billing_credit_discrepancies_invoice
    ON billing_credit_discrepancies (branch_id, invoice_id, raised_at);
