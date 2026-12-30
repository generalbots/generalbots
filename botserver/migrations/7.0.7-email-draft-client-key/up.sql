-- #3680 — client-generated draft identity makes autosave retries idempotent.
ALTER TABLE email_drafts ADD COLUMN IF NOT EXISTS client_draft_key VARCHAR(120);
CREATE UNIQUE INDEX IF NOT EXISTS idx_email_drafts_user_client_key
    ON email_drafts(user_id, client_draft_key)
    WHERE client_draft_key IS NOT NULL;
