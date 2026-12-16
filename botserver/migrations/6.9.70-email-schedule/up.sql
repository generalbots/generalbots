-- #3805 — schedule a composed message for a chosen instant.
--
-- The `scheduled_emails` table from 6.1.5 already stores the message, the
-- instant, a status and the attempt count, so the scheduling worker reuses it
-- instead of adding a second queue. It was missing the columns the composer
-- sends: the mailbox the message goes out from, the body format, the tracking
-- choices of that message and the reply headers. `claimed_at`/`claimed_by` are
-- the idempotent claim: a job is only picked up while its claim is empty (or
-- stale because the worker died mid-send).

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS account_id UUID;

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS is_html BOOLEAN NOT NULL DEFAULT true;

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS track_opens BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS tracking_disclosure BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS notify_opens BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS in_reply_to TEXT;

-- `references` is reserved in SQL; the header is stored under a plain name.
ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS references_header TEXT;

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS claimed_at TIMESTAMPTZ;

ALTER TABLE scheduled_emails
    ADD COLUMN IF NOT EXISTS claimed_by UUID;

-- The worker filters on status + scheduled_at on every tick; the partial index
-- from 6.1.5 already covers the due scan. A legacy row cannot be sent because
-- the outbound path needs its mailbox, so the claim only looks at rows that
-- have one.

CREATE INDEX IF NOT EXISTS idx_scheduled_emails_account ON scheduled_emails(account_id)
    WHERE status = 'pending';
