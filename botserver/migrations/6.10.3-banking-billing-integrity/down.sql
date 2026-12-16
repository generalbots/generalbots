DROP TABLE IF EXISTS billing_payment_reversals;
DROP TABLE IF EXISTS billing_payment_allocations;
DROP TABLE IF EXISTS billing_invoice_operations;

DROP INDEX IF EXISTS uq_banking_reconcile_matches_platform;
DROP INDEX IF EXISTS uq_banking_reconcile_matches_bank;

DO $$
BEGIN
    IF to_regclass('public.banking_reconcile_matches') IS NOT NULL THEN
        ALTER TABLE banking_reconcile_matches DROP COLUMN IF EXISTS reason;
        ALTER TABLE banking_reconcile_matches DROP COLUMN IF EXISTS status;
        ALTER TABLE banking_reconcile_matches DROP COLUMN IF EXISTS amount;
        ALTER TABLE banking_reconcile_matches DROP COLUMN IF EXISTS currency;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_reconcile_results') IS NOT NULL THEN
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS error_reason;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS unmatched_amount;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS suggested_amount;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS confirmed_amount;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS window_end;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS window_start;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS currency;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS account_id;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS run_kind;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS synthetic;
        ALTER TABLE banking_reconcile_results DROP COLUMN IF EXISTS verified;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_platforms') IS NOT NULL THEN
        ALTER TABLE banking_platforms DROP COLUMN IF EXISTS last_verified_sync_at;
        ALTER TABLE banking_platforms DROP COLUMN IF EXISTS last_sync_error;
        ALTER TABLE banking_platforms DROP COLUMN IF EXISTS last_sync_outcome;
        ALTER TABLE banking_platforms DROP COLUMN IF EXISTS last_sync_attempt_at;
    END IF;
END $$;

DROP INDEX IF EXISTS idx_banking_transactions_booking;

DO $$
BEGIN
    IF to_regclass('public.banking_transactions') IS NOT NULL THEN
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS booked_at;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS counterparty;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS external_reference;
        ALTER TABLE banking_transactions DROP COLUMN IF EXISTS side;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_accounts') IS NOT NULL THEN
        ALTER TABLE banking_accounts DROP COLUMN IF EXISTS last_verified_sync_at;
        ALTER TABLE banking_accounts DROP COLUMN IF EXISTS last_sync_error;
        ALTER TABLE banking_accounts DROP COLUMN IF EXISTS last_sync_outcome;
        ALTER TABLE banking_accounts DROP COLUMN IF EXISTS last_sync_attempt_at;
        ALTER TABLE banking_accounts DROP COLUMN IF EXISTS timezone;
        ALTER TABLE banking_accounts DROP COLUMN IF EXISTS provider_id;
    END IF;
END $$;
