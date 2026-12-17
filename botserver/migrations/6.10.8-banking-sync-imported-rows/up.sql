-- #4381 — persist the verified imported-row count alongside the explicit sync
-- outcome. Historical last_sync values stay untouched for audit and are never
-- promoted to last_verified_sync_at by this migration.

DO $$
BEGIN
    IF to_regclass('public.banking_accounts') IS NOT NULL THEN
        ALTER TABLE banking_accounts
            ADD COLUMN IF NOT EXISTS last_imported_rows BIGINT NOT NULL DEFAULT 0;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_platforms') IS NOT NULL THEN
        ALTER TABLE banking_platforms
            ADD COLUMN IF NOT EXISTS last_imported_rows BIGINT NOT NULL DEFAULT 0;
    END IF;
END $$;
