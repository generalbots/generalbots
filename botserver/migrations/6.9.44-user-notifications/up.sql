-- #3370 — server-backed in-app notifications.
--
-- Sharing a document/slide/note/task with a person used to write the grant and
-- nothing else: no in-app signal and no email left the recipient unaware. This
-- table is the in-app feed the shell bell reads. One row per (user, kind,
-- resource): re-sharing an item updates nothing and therefore never notifies
-- twice. Delivery state is recorded separately so a failed email is visible
-- instead of being reported as success.
CREATE TABLE IF NOT EXISTS user_notifications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID NOT NULL,
    org_id UUID,
    kind TEXT NOT NULL,
    resource_type TEXT NOT NULL,
    resource_id TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    deep_app TEXT,
    deep_params JSONB NOT NULL DEFAULT '{}'::jsonb,
    actor_id TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    read_at TIMESTAMPTZ,
    emailed_at TIMESTAMPTZ,
    email_error TEXT
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_user_notifications_dedupe
    ON user_notifications (user_id, kind, resource_type, resource_id);

CREATE INDEX IF NOT EXISTS idx_user_notifications_feed
    ON user_notifications (user_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_user_notifications_unread
    ON user_notifications (user_id, read_at)
    WHERE read_at IS NULL;
