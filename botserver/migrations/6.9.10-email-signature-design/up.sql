-- #3484 — the signature editor keeps the editable vector and the guided
-- design apart from the output appended to delivered mail, and carries the
-- rendered JPEG that travels as a Content-ID inline part.
ALTER TABLE email_signatures
    ADD COLUMN IF NOT EXISTS source_svg TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS design_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN IF NOT EXISTS account_scope JSONB NOT NULL
        DEFAULT '{"accounts":[],"use_new":true,"use_reply":true}'::jsonb,
    ADD COLUMN IF NOT EXISTS image_cid TEXT,
    ADD COLUMN IF NOT EXISTS image_alt TEXT,
    ADD COLUMN IF NOT EXISTS image_jpeg BYTEA;

-- Signatures are user-scoped; the legacy NOT NULL branch column is still
-- required by older rows, so new inserts inherit the fallback branch.
ALTER TABLE email_signatures
    ALTER COLUMN branch_id SET DEFAULT '00000000-0000-0000-0000-000000000000';

-- List views resolve "the default signature of this account" without scanning
-- the JPEG, so the output rows stay small.
CREATE INDEX IF NOT EXISTS idx_email_signatures_user_default
    ON email_signatures (user_id, is_default, is_active);
