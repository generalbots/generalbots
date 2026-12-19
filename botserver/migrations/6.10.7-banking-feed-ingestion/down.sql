-- Rollback for #4387. Only additive feed objects/columns are removed; existing
-- banking_transactions, bank_transactions, accounts, allocations and audit
-- history written before the migration are preserved.

DROP TABLE IF EXISTS banking_feed_job_locks;
DROP TABLE IF EXISTS banking_feed_events;
DROP TABLE IF EXISTS banking_feed_transaction_history;
DROP TABLE IF EXISTS banking_feed_quarantine;
DROP TABLE IF EXISTS banking_feed_import_runs;
DROP TABLE IF EXISTS banking_feed_checkpoints;
DROP TABLE IF EXISTS banking_feed_accounts;
DROP TABLE IF EXISTS banking_feed_migration_audit;

DROP INDEX IF EXISTS uq_banking_transactions_source_key;
DROP INDEX IF EXISTS idx_banking_transactions_provider_scope;

DO $$
BEGIN
    IF to_regclass('public.banking_transactions') IS NOT NULL THEN
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS correction_review_required;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS allocation_linked;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS import_run_id;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS reversal_of;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS value_date;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS source_reference;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS revision;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS external_transaction_id;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS source_account_id;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS connection_id;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS environment;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS provider_slug;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS provenance;
    END IF;
    IF to_regclass('public.bank_transactions') IS NOT NULL THEN
        ALTER TABLE bank_transactions DROP COLUMN IF EXISTS provenance;
    END IF;
END $$;
