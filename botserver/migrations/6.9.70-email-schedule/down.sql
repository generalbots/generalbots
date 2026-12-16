DROP INDEX IF EXISTS idx_scheduled_emails_account;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS claimed_by;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS claimed_at;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS references_header;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS in_reply_to;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS notify_opens;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS tracking_disclosure;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS track_opens;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS is_html;

ALTER TABLE scheduled_emails
    DROP COLUMN IF EXISTS account_id;
