-- #3484 follow-up — signature design columns for databases that already
-- applied 6.9.10-email-signature-design before the columns were added.
-- Idempotent: fresh databases also run 6.9.10, so every statement is guarded.
ALTER TABLE email_signatures
    ADD COLUMN IF NOT EXISTS source_svg TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS design_json JSONB NOT NULL DEFAULT '{}'::jsonb,
    ADD COLUMN IF NOT EXISTS account_scope JSONB NOT NULL
        DEFAULT '{"accounts":[],"use_new":true,"use_reply":true}'::jsonb,
    ADD COLUMN IF NOT EXISTS image_cid TEXT,
    ADD COLUMN IF NOT EXISTS image_alt TEXT,
    ADD COLUMN IF NOT EXISTS image_jpeg BYTEA;

ALTER TABLE email_signatures
    ALTER COLUMN branch_id SET DEFAULT '00000000-0000-0000-0000-000000000000';

CREATE INDEX IF NOT EXISTS idx_email_signatures_user_default
    ON email_signatures (user_id, is_default, is_active);
