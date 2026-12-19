-- #4387 Banking feed ingestion: import provider transactions once, retain corrections.
--
-- Read-model inventory before this migration:
--   * `bank_transactions` is owned by cash-flow sheet imports (`bank =
--     'cashflow-import:<period>'`) and manual/legacy reconciliation rows. It is
--     NOT a bank-feed store and period replacement only touches rows with the
--     cashflow sheet provenance marker.
--   * `banking_transactions` is the single authoritative read model for the
--     Banking API, imported provider feeds and Billing credit review. Existing
--     Banking API/manual rows are preserved as provenance='manual'; cash-flow
--     sheet rows stay in `bank_transactions` and are never summed into the
--     provider feed read model.
--
-- The migration is additive and preserves every existing row. Counts are
-- recorded before and after the additive change in the audit table so a
-- deployment can verify no row was dropped or duplicated. Rollback: down.sql
-- drops only the feed tables/columns introduced here; existing banking and
-- cash-flow records remain intact.

CREATE TABLE IF NOT EXISTS banking_feed_migration_audit (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    table_name TEXT NOT NULL,
    rows_before BIGINT NOT NULL,
    rows_after BIGINT NOT NULL,
    checked_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

DO $$
DECLARE
    before_count BIGINT := 0;
BEGIN
    IF to_regclass('public.banking_transactions') IS NOT NULL THEN
        EXECUTE 'SELECT COUNT(*) FROM banking_transactions' INTO before_count;
    END IF;
    INSERT INTO banking_feed_migration_audit (table_name, rows_before, rows_after)
    VALUES ('banking_transactions', before_count, before_count);
END $$;

DO $$
BEGIN
    IF to_regclass('public.bank_transactions') IS NOT NULL THEN
        ALTER TABLE bank_transactions ADD COLUMN IF NOT EXISTS provenance VARCHAR(24) NOT NULL DEFAULT 'manual';
        UPDATE bank_transactions
           SET provenance = 'cashflow_sheet'
         WHERE bank LIKE 'cashflow-import:%'
           AND provenance = 'manual';
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_transactions') IS NOT NULL THEN
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS provenance VARCHAR(24) NOT NULL DEFAULT 'manual';
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS provider_slug TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS environment TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS connection_id UUID;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS source_account_id TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS external_transaction_id TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS revision BIGINT NOT NULL DEFAULT 1;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS source_reference TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS value_date DATE;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS reversal_of TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS import_run_id TEXT;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS allocation_linked BOOLEAN NOT NULL DEFAULT FALSE;
        ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS correction_review_required BOOLEAN NOT NULL DEFAULT FALSE;
        UPDATE banking_transactions SET provenance = 'manual' WHERE provenance IS NULL OR provenance = '';
        CREATE UNIQUE INDEX IF NOT EXISTS uq_banking_transactions_source_key
            ON banking_transactions (branch_id, provider_slug, environment, source_account_id, currency, external_transaction_id)
            WHERE provenance = 'provider' AND external_transaction_id IS NOT NULL;
        CREATE INDEX IF NOT EXISTS idx_banking_transactions_provider_scope
            ON banking_transactions (branch_id, provider_slug, environment, source_account_id);
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS banking_feed_accounts (
    id UUID PRIMARY KEY,
    connection_id UUID NOT NULL,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    owner_user_id UUID NOT NULL,
    provider_slug TEXT NOT NULL,
    environment TEXT NOT NULL DEFAULT 'sandbox',
    external_account_id TEXT NOT NULL,
    local_account_id UUID,
    masked_label TEXT NOT NULL DEFAULT '',
    currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
    account_type TEXT NOT NULL DEFAULT 'checking',
    available_balance NUMERIC(18,4),
    booked_balance NUMERIC(18,4),
    balance_as_of TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (branch_id, provider_slug, environment, external_account_id)
);

CREATE INDEX IF NOT EXISTS idx_banking_feed_accounts_connection
    ON banking_feed_accounts (connection_id, updated_at DESC);

CREATE TABLE IF NOT EXISTS banking_feed_checkpoints (
    connection_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    provider_slug TEXT NOT NULL,
    environment TEXT NOT NULL DEFAULT 'sandbox',
    source_account_id TEXT NOT NULL,
    cursor TEXT,
    window_end TIMESTAMPTZ,
    last_success_run TEXT,
    last_success_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (connection_id, source_account_id)
);

CREATE TABLE IF NOT EXISTS banking_feed_import_runs (
    id UUID PRIMARY KEY,
    connection_id UUID NOT NULL,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    owner_user_id UUID NOT NULL,
    provider_slug TEXT NOT NULL,
    environment TEXT NOT NULL DEFAULT 'sandbox',
    run_id TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending',
    added INTEGER NOT NULL DEFAULT 0,
    updated INTEGER NOT NULL DEFAULT 0,
    skipped INTEGER NOT NULL DEFAULT 0,
    failed INTEGER NOT NULL DEFAULT 0,
    quarantined INTEGER NOT NULL DEFAULT 0,
    cursor_before TEXT,
    cursor_after TEXT,
    window_start TIMESTAMPTZ,
    window_end TIMESTAMPTZ,
    error_reason TEXT,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at TIMESTAMPTZ,
    UNIQUE (connection_id, run_id)
);

CREATE INDEX IF NOT EXISTS idx_banking_feed_import_runs_connection
    ON banking_feed_import_runs (connection_id, started_at DESC);

CREATE TABLE IF NOT EXISTS banking_feed_quarantine (
    id UUID PRIMARY KEY,
    connection_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    provider_slug TEXT NOT NULL,
    environment TEXT NOT NULL DEFAULT 'sandbox',
    source_account_id TEXT NOT NULL,
    import_run_id TEXT NOT NULL,
    reason TEXT NOT NULL,
    amount NUMERIC(18,4) NOT NULL DEFAULT 0,
    currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
    booking_date TEXT NOT NULL DEFAULT '',
    payload_digest TEXT,
    resolved BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_banking_feed_quarantine_scope
    ON banking_feed_quarantine (connection_id, resolved, created_at DESC);

CREATE TABLE IF NOT EXISTS banking_feed_transaction_history (
    id UUID PRIMARY KEY,
    banking_transaction_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    provider_slug TEXT NOT NULL,
    environment TEXT NOT NULL DEFAULT 'sandbox',
    source_account_id TEXT NOT NULL,
    external_transaction_id TEXT NOT NULL,
    import_run_id TEXT NOT NULL,
    revision BIGINT NOT NULL DEFAULT 1,
    status VARCHAR(30) NOT NULL,
    amount NUMERIC(18,4) NOT NULL,
    currency VARCHAR(8) NOT NULL,
    booking_date TEXT NOT NULL,
    value_date DATE,
    source_reference TEXT,
    reversal_of TEXT,
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_banking_feed_history_transaction
    ON banking_feed_transaction_history (banking_transaction_id, recorded_at DESC);

CREATE TABLE IF NOT EXISTS banking_feed_events (
    id UUID PRIMARY KEY,
    provider_slug TEXT NOT NULL,
    event_id TEXT NOT NULL,
    connection_id UUID,
    source_account_id TEXT,
    signature_verified BOOLEAN NOT NULL DEFAULT FALSE,
    payload_digest TEXT,
    status TEXT NOT NULL DEFAULT 'received',
    coalesced_count INTEGER NOT NULL DEFAULT 1,
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    processed_at TIMESTAMPTZ,
    UNIQUE (provider_slug, event_id)
);

CREATE INDEX IF NOT EXISTS idx_banking_feed_events_connection
    ON banking_feed_events (connection_id, status, received_at DESC);

CREATE TABLE IF NOT EXISTS banking_feed_job_locks (
    connection_id UUID NOT NULL,
    source_account_id TEXT NOT NULL,
    lease_token UUID NOT NULL,
    locked_until TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (connection_id, source_account_id)
);

DO $$
DECLARE
    after_count BIGINT := 0;
    before_count BIGINT := 0;
BEGIN
    IF to_regclass('public.banking_transactions') IS NOT NULL THEN
        EXECUTE 'SELECT COUNT(*) FROM banking_transactions' INTO after_count;
    END IF;
    SELECT rows_before INTO before_count
      FROM banking_feed_migration_audit
     WHERE table_name = 'banking_transactions'
     ORDER BY checked_at ASC LIMIT 1;
    IF before_count IS NULL THEN
        before_count := after_count;
    END IF;
    INSERT INTO banking_feed_migration_audit (table_name, rows_before, rows_after)
    VALUES ('banking_transactions_after', before_count, after_count);
    IF before_count <> after_count THEN
        RAISE EXCEPTION 'banking_transactions row count changed during additive migration: before=%, after=%',
            before_count, after_count;
    END IF;
END $$;
