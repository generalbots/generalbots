-- #4380 P0 financial-integrity guard rails for Banking and Billing.
--
-- Banking:
--   * explicit sync outcome/attempt state without promoting legacy timestamps;
--   * real statement fields and reporting timezone on accounts;
--   * verified reconciliation runs separated from historical synthetic runs.
-- Billing:
--   * invoice creation operation idempotency within a branch;
--   * atomic payment allocation identity/source uniqueness plus audit columns;
--   * linked reversal records preserving the original payment/allocation.

-- ---------------------------------------------------------------------------
-- Banking
-- ---------------------------------------------------------------------------

DO $$
BEGIN
    IF to_regclass('public.banking_accounts') IS NOT NULL THEN
        ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS provider_id TEXT;
        ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS timezone TEXT NOT NULL DEFAULT 'UTC';
        ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_sync_attempt_at TIMESTAMPTZ;
        ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_sync_outcome VARCHAR(30) NOT NULL DEFAULT 'never_synced';
        ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_sync_error TEXT;
        ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_verified_sync_at TIMESTAMPTZ;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_transactions') IS NOT NULL THEN
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS side VARCHAR(16) NOT NULL DEFAULT 'bank';
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS external_reference TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS counterparty TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS booked_at TIMESTAMPTZ;
        UPDATE banking_transactions SET booked_at = created_at WHERE booked_at IS NULL;
        ALTER TABLE banking_transactions ALTER COLUMN booked_at SET DEFAULT NOW();
        ALTER TABLE banking_transactions ALTER COLUMN booked_at SET NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_banking_transactions_booking
            ON banking_transactions (branch_id, currency, booked_at);
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_platforms') IS NOT NULL THEN
        ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_sync_attempt_at TIMESTAMPTZ;
        ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_sync_outcome VARCHAR(30) NOT NULL DEFAULT 'never_synced';
        ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_sync_error TEXT;
        ALTER TABLE banking_platforms ADD COLUMN IF NOT EXISTS last_verified_sync_at TIMESTAMPTZ;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_reconcile_results') IS NOT NULL THEN
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS verified BOOLEAN NOT NULL DEFAULT FALSE;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS synthetic BOOLEAN NOT NULL DEFAULT TRUE;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS run_kind VARCHAR(30) NOT NULL DEFAULT 'synthetic';
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS account_id UUID;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS currency VARCHAR(8);
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS window_start TIMESTAMPTZ;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS window_end TIMESTAMPTZ;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS confirmed_amount NUMERIC(18,4) NOT NULL DEFAULT 0;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS suggested_amount NUMERIC(18,4) NOT NULL DEFAULT 0;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS unmatched_amount NUMERIC(18,4) NOT NULL DEFAULT 0;
        ALTER TABLE banking_reconcile_results ADD COLUMN IF NOT EXISTS error_reason TEXT;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_reconcile_matches') IS NOT NULL THEN
        ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS currency VARCHAR(8);
        ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS amount NUMERIC(18,4);
        ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS status VARCHAR(20) NOT NULL DEFAULT 'confirmed';
        ALTER TABLE banking_reconcile_matches ADD COLUMN IF NOT EXISTS reason TEXT;
        IF NOT EXISTS (
            SELECT 1 FROM banking_reconcile_matches
            GROUP BY branch_id, bank_id HAVING COUNT(*) > 1
        ) THEN
            CREATE UNIQUE INDEX IF NOT EXISTS uq_banking_reconcile_matches_bank
                ON banking_reconcile_matches (branch_id, bank_id);
        END IF;
        IF NOT EXISTS (
            SELECT 1 FROM banking_reconcile_matches
            GROUP BY branch_id, platform_id HAVING COUNT(*) > 1
        ) THEN
            CREATE UNIQUE INDEX IF NOT EXISTS uq_banking_reconcile_matches_platform
                ON banking_reconcile_matches (branch_id, platform_id);
        END IF;
    END IF;
END $$;

-- ---------------------------------------------------------------------------
-- Billing
-- ---------------------------------------------------------------------------

CREATE TABLE IF NOT EXISTS billing_invoice_operations (
    branch_id UUID NOT NULL,
    operation_id TEXT NOT NULL,
    invoice_id UUID NOT NULL,
    request_fingerprint TEXT NOT NULL,
    actor TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (branch_id, operation_id)
);

CREATE INDEX IF NOT EXISTS idx_billing_invoice_operations_invoice
    ON billing_invoice_operations (invoice_id);

CREATE TABLE IF NOT EXISTS billing_payment_allocations (
    id UUID PRIMARY KEY,
    branch_id UUID NOT NULL,
    invoice_id UUID,
    payment_id UUID NOT NULL,
    allocation_identity TEXT NOT NULL,
    source_type VARCHAR(30) NOT NULL DEFAULT 'manual',
    source_transaction_id TEXT,
    amount NUMERIC(15,2) NOT NULL,
    currency VARCHAR(3) NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'posted',
    actor TEXT,
    reason TEXT,
    old_amount_paid NUMERIC(15,2) NOT NULL DEFAULT 0,
    new_amount_paid NUMERIC(15,2) NOT NULL DEFAULT 0,
    old_amount_due NUMERIC(15,2) NOT NULL DEFAULT 0,
    new_amount_due NUMERIC(15,2) NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_allocations_identity
    ON billing_payment_allocations (branch_id, allocation_identity);
CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_allocations_source
    ON billing_payment_allocations (branch_id, source_type, source_transaction_id)
    WHERE source_transaction_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_allocations_payment
    ON billing_payment_allocations (payment_id);
CREATE INDEX IF NOT EXISTS idx_billing_payment_allocations_invoice
    ON billing_payment_allocations (branch_id, invoice_id);

CREATE TABLE IF NOT EXISTS billing_payment_reversals (
    id UUID PRIMARY KEY,
    branch_id UUID NOT NULL,
    payment_id UUID NOT NULL,
    allocation_id UUID,
    invoice_id UUID,
    operation_key TEXT,
    amount NUMERIC(15,2) NOT NULL,
    currency VARCHAR(3) NOT NULL,
    reason TEXT,
    actor TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payment_reversals_key
    ON billing_payment_reversals (branch_id, operation_key)
    WHERE operation_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_billing_payment_reversals_payment
    ON billing_payment_reversals (branch_id, payment_id);
