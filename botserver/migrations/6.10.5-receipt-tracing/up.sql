-- #4390 Receipt tracing without counting bank deposits as new revenue.
--
-- A bank statement line, an allocated receipt and an earned invoice are kept
-- as separate facts. `billing_receipt_traces` is the append-only audit trail
-- that links the consented account/source entry, import run, reviewer
-- decision, billing payment, invoice and any explicit ERP entry. It stores
-- stable identifiers, dates, sanitized reason text and before/after amounts
-- only: no tokens, raw statement text, full account numbers or payer data.
--
-- Existing payments, invoices, allocations and reversals are preserved.
-- Unmapped receipts stay explicitly unposted (erp_entry_id IS NULL); no
-- synthetic ERP rows are created by this migration.
--
-- Rollback: run down.sql. It drops only this trace table and its guard
-- function; posted payments, invoices, allocations and reversals remain.

CREATE TABLE IF NOT EXISTS billing_receipt_traces (
    id UUID PRIMARY KEY,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID,
    operation_id TEXT NOT NULL,
    event_type VARCHAR(60) NOT NULL,
    actor TEXT NOT NULL DEFAULT 'system',
    event_time TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    source VARCHAR(60) NOT NULL DEFAULT 'billing',
    reason TEXT,
    receipt_id UUID NOT NULL,
    payment_id UUID,
    invoice_id UUID,
    source_transaction_id UUID,
    import_run_id TEXT,
    consent_connection_id UUID,
    account_masked TEXT,
    reviewer_id TEXT,
    reviewer_decision VARCHAR(40),
    reviewed_at TIMESTAMPTZ,
    amount NUMERIC(15,2) NOT NULL DEFAULT 0,
    currency VARCHAR(3) NOT NULL,
    before_amount NUMERIC(15,2),
    after_amount NUMERIC(15,2),
    booking_date DATE,
    payment_date DATE,
    invoice_date DATE,
    reversal_of_payment_id UUID,
    erp_entry_id UUID,
    erp_account_code TEXT,
    erp_journal_id TEXT,
    erp_posting_path TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_receipt_traces_operation
    ON billing_receipt_traces (branch_id, operation_id);
CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_scope
    ON billing_receipt_traces (org_id, branch_id, currency, event_time);
CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_payment
    ON billing_receipt_traces (branch_id, payment_id);
CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_invoice
    ON billing_receipt_traces (branch_id, invoice_id, event_time);
CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_source
    ON billing_receipt_traces (branch_id, source_transaction_id);
CREATE INDEX IF NOT EXISTS idx_billing_receipt_traces_consent
    ON billing_receipt_traces (branch_id, consent_connection_id, event_time);

-- The audit trail is append-only: corrections add a new linked event instead
-- of rewriting the original closed-period evidence.
CREATE OR REPLACE FUNCTION billing_receipt_traces_append_only()
RETURNS trigger
LANGUAGE plpgsql
AS $$
BEGIN
    RAISE EXCEPTION 'billing_receipt_traces is append-only';
END;
$$;

DROP TRIGGER IF EXISTS trg_billing_receipt_traces_append_only
    ON billing_receipt_traces;
CREATE TRIGGER trg_billing_receipt_traces_append_only
    BEFORE UPDATE OR DELETE ON billing_receipt_traces
    FOR EACH ROW EXECUTE FUNCTION billing_receipt_traces_append_only();
