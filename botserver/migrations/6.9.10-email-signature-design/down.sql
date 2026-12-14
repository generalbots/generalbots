-- #3484 — reversible: the delivered output (content_html/content_plain) and
-- the existing defaults are untouched by the rollback.
ALTER TABLE email_signatures
    ALTER COLUMN branch_id DROP DEFAULT,
    DROP COLUMN IF EXISTS source_svg,
    DROP COLUMN IF EXISTS design_json,
    DROP COLUMN IF EXISTS account_scope,
    DROP COLUMN IF EXISTS image_cid,
    DROP COLUMN IF EXISTS image_alt,
    DROP COLUMN IF EXISTS image_jpeg;

DROP INDEX IF EXISTS idx_email_signatures_user_default;
