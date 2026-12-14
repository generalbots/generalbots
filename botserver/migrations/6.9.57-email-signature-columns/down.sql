DROP INDEX IF EXISTS idx_email_signatures_user_default;

ALTER TABLE email_signatures
    DROP COLUMN IF EXISTS image_jpeg,
    DROP COLUMN IF EXISTS image_alt,
    DROP COLUMN IF EXISTS image_cid,
    DROP COLUMN IF EXISTS account_scope,
    DROP COLUMN IF EXISTS design_json,
    DROP COLUMN IF EXISTS source_svg;

ALTER TABLE email_signatures
    ALTER COLUMN branch_id DROP DEFAULT;
