//! Runtime mirror of migration `6.10.7-banking-feed-ingestion` (#4387).
//!
//! Read-model inventory: `bank_transactions` stores cash-flow sheet rows,
//! while `banking_transactions` is the single authoritative read model for
//! provider feeds, the Banking API and Billing credit review. Existing banking
//! rows keep provenance='manual'.
//!
//! Additive only: no row is deleted or rewritten during schema preparation.

use diesel::RunQueryDsl;

use crate::error::IntegrationError;

pub fn ensure_feed_schema(conn: &mut diesel::PgConnection) -> Result<(), IntegrationError> {
    for statement in BASE_TABLES {
        diesel::sql_query(*statement).execute(conn)?;
    }
    for statement in TRANSACTION_COLUMNS {
        diesel::sql_query(*statement).execute(conn)?;
    }
    diesel::sql_query(
        "DO $$
         BEGIN
             IF to_regclass('public.bank_transactions') IS NOT NULL THEN
                 ALTER TABLE bank_transactions ADD COLUMN IF NOT EXISTS provenance VARCHAR(24) NOT NULL DEFAULT 'manual';
                 UPDATE bank_transactions SET provenance = 'cashflow_sheet'
                  WHERE bank LIKE 'cashflow-import:%' AND provenance = 'manual';
             END IF;
         END $$",
    )
    .execute(conn)?;
    for statement in FEED_TABLES {
        diesel::sql_query(*statement).execute(conn)?;
    }
    Ok(())
}

const BASE_TABLES: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS banking_accounts (
        id UUID PRIMARY KEY,
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        bank TEXT NOT NULL,
        agency TEXT NOT NULL DEFAULT '',
        account_number TEXT NOT NULL DEFAULT '',
        account_type TEXT NOT NULL DEFAULT 'checking',
        balance NUMERIC(18,4) NOT NULL DEFAULT 0,
        currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
        last_sync TIMESTAMPTZ,
        status VARCHAR(30) NOT NULL DEFAULT 'active',
        provider_id TEXT,
        timezone TEXT NOT NULL DEFAULT 'UTC',
        last_sync_attempt_at TIMESTAMPTZ,
        last_sync_outcome VARCHAR(30) NOT NULL DEFAULT 'never_synced',
        last_sync_error TEXT,
        last_verified_sync_at TIMESTAMPTZ
    )",
    "CREATE TABLE IF NOT EXISTS banking_transactions (
        id UUID PRIMARY KEY,
        account_id UUID NOT NULL,
        kind VARCHAR(30) NOT NULL DEFAULT 'credit',
        amount NUMERIC(18,4) NOT NULL DEFAULT 0,
        currency VARCHAR(8) NOT NULL DEFAULT 'BRL',
        description TEXT NOT NULL DEFAULT '',
        status VARCHAR(30) NOT NULL DEFAULT 'posted',
        created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
        side VARCHAR(16) NOT NULL DEFAULT 'bank',
        external_reference TEXT,
        counterparty TEXT,
        booked_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
];

const TRANSACTION_COLUMNS: &[&str] = &[
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS booked_at TIMESTAMPTZ NOT NULL DEFAULT NOW()",
    "ALTER TABLE banking_accounts ADD COLUMN IF NOT EXISTS last_imported_rows BIGINT NOT NULL DEFAULT 0",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS provenance VARCHAR(24) NOT NULL DEFAULT 'manual'",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS provider_slug TEXT",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS environment TEXT",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS connection_id UUID",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS source_account_id TEXT",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS external_transaction_id TEXT",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS revision BIGINT NOT NULL DEFAULT 1",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS source_reference TEXT",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS value_date DATE",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS reversal_of TEXT",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS import_run_id TEXT",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS allocation_linked BOOLEAN NOT NULL DEFAULT FALSE",
    "ALTER TABLE banking_transactions ADD COLUMN IF NOT EXISTS correction_review_required BOOLEAN NOT NULL DEFAULT FALSE",
    "CREATE UNIQUE INDEX IF NOT EXISTS uq_banking_transactions_source_key ON banking_transactions (branch_id, provider_slug, environment, source_account_id, currency, external_transaction_id) WHERE provenance = 'provider' AND external_transaction_id IS NOT NULL",
];

const FEED_TABLES: &[&str] = &[
    "CREATE TABLE IF NOT EXISTS banking_feed_migration_audit (
        id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
        table_name TEXT NOT NULL,
        rows_before BIGINT NOT NULL,
        rows_after BIGINT NOT NULL,
        checked_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
    )",
    "CREATE TABLE IF NOT EXISTS banking_feed_accounts (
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
    )",
    "CREATE TABLE IF NOT EXISTS banking_feed_checkpoints (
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
    )",
    "CREATE TABLE IF NOT EXISTS banking_feed_import_runs (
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
    )",
    "CREATE TABLE IF NOT EXISTS banking_feed_quarantine (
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
    )",
    "CREATE TABLE IF NOT EXISTS banking_feed_transaction_history (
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
    )",
    "CREATE TABLE IF NOT EXISTS banking_feed_events (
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
    )",
    "CREATE TABLE IF NOT EXISTS banking_feed_job_locks (
        connection_id UUID NOT NULL,
        source_account_id TEXT NOT NULL,
        lease_token UUID NOT NULL,
        locked_until TIMESTAMPTZ NOT NULL,
        updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
        PRIMARY KEY (connection_id, source_account_id)
    )",
];
