DO $$
BEGIN
    IF to_regclass('public.banking_accounts') IS NOT NULL THEN
        ALTER TABLE banking_accounts DROP COLUMN IF EXISTS last_imported_rows;
    END IF;
END $$;

DO $$
BEGIN
    IF to_regclass('public.banking_platforms') IS NOT NULL THEN
        ALTER TABLE banking_platforms DROP COLUMN IF EXISTS last_imported_rows;
    END IF;
END $$;
