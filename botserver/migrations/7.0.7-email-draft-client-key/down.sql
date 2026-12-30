DROP INDEX IF EXISTS idx_email_drafts_user_client_key;
ALTER TABLE email_drafts DROP COLUMN IF EXISTS client_draft_key;
