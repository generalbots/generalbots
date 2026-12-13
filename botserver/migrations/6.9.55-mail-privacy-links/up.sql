-- Mail privacy (#3468/#3469) and thread records (#3486).
--
-- Read tracking stopped being a plain counter: a pixel request is a raw image
-- load that may come from a scanner, a preview or a privacy proxy. The columns
-- below let the sender see an *estimate* with its uncertainty, revoke a token,
-- and ask for at most one "possible open" notification per message. No IP and
-- no user agent are kept for a new event; the legacy columns stay because the
-- existing rows still need to render, but the pixel path never writes them.
ALTER TABLE sent_email_tracking
    ADD COLUMN IF NOT EXISTS eligible_read_count INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_activity_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS revoked_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS notify_opens BOOLEAN NOT NULL DEFAULT false,
    ADD COLUMN IF NOT EXISTS notified_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS public_origin TEXT;

-- One row per raw image load; classification is synthetic (see
-- tracking_guard::classify) so a security product is never identified.
CREATE TABLE IF NOT EXISTS sent_email_tracking_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    tracking_id UUID NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    classification TEXT NOT NULL,
    eligible BOOLEAN NOT NULL DEFAULT false
);

CREATE INDEX IF NOT EXISTS idx_sent_tracking_events
    ON sent_email_tracking_events (tracking_id, received_at DESC);

-- Related records linked from a conversation. Rows are never edited: unlinking
-- writes a new state, so the audit trail keeps who linked what and when.
CREATE TABLE IF NOT EXISTS mail_thread_record_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    thread_id UUID NOT NULL,
    account_id UUID NOT NULL,
    user_id UUID NOT NULL,
    record_type TEXT NOT NULL,
    record_id UUID NOT NULL,
    title TEXT,
    state TEXT NOT NULL DEFAULT 'linked',
    linked_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    unlinked_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_mail_thread_links_active
    ON mail_thread_record_links (thread_id, record_type, record_id)
    WHERE state = 'linked';
CREATE INDEX IF NOT EXISTS idx_mail_thread_links_audit
    ON mail_thread_record_links (thread_id, linked_at DESC);

-- Follow-up actions started from a conversation. The unique key makes a retry
-- or a double click resolve to the action that already exists instead of
-- creating a second task, event or copy.
CREATE TABLE IF NOT EXISTS mail_thread_actions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    thread_id UUID NOT NULL,
    account_id UUID NOT NULL,
    user_id UUID NOT NULL,
    action_type TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL DEFAULT 'prepared',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_mail_thread_actions_idempotent
    ON mail_thread_actions (thread_id, action_type, idempotency_key);
