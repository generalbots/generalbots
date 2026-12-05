-- #3149 — Meet messaging and threads.
--
-- A reply keeps the message it answers in `reply_to` and stores the thread it
-- belongs to in `thread_root_id` (a reply to a reply points at the same root).
-- The channel view lists roots only; the thread panel lists one root's replies.
--
-- `client_message_id` makes send idempotent: a retried request with the same
-- key returns the message that already exists instead of duplicating it.
--
-- A delete is soft. The row stays as a tombstone (`is_deleted`, `deleted_at`,
-- `deleted_by`) so replies keep their parent and the audit trail survives.
ALTER TABLE meet_conversation_messages
    ADD COLUMN IF NOT EXISTS thread_root_id UUID REFERENCES meet_conversation_messages(id) ON DELETE SET NULL,
    ADD COLUMN IF NOT EXISTS mentions JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS client_message_id TEXT,
    ADD COLUMN IF NOT EXISTS is_deleted BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS deleted_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS deleted_by UUID;

CREATE INDEX IF NOT EXISTS idx_meet_conv_messages_thread
    ON meet_conversation_messages (thread_root_id);

CREATE UNIQUE INDEX IF NOT EXISTS idx_meet_conv_messages_idempotency
    ON meet_conversation_messages (conversation_id, client_message_id)
    WHERE client_message_id IS NOT NULL;

-- Conversations become org/branch scoped. They were bot scoped only, so a
-- query could never filter on the tenant it belonged to. The values are
-- backfilled from the bot row and kept nullable for rows whose bot is gone.
ALTER TABLE meet_conversations
    ADD COLUMN IF NOT EXISTS org_id UUID,
    ADD COLUMN IF NOT EXISTS branch_id UUID;

UPDATE meet_conversations c
SET org_id = b.org_id, branch_id = b.branch_id
FROM bots b
WHERE b.id = c.bot_id AND (c.org_id IS NULL OR c.branch_id IS NULL);

CREATE INDEX IF NOT EXISTS idx_meet_conversations_scope
    ON meet_conversations (org_id, branch_id);

-- Per-user read marker: unread is "messages newer than last_read_at from
-- someone else". Scoped by conversation, which already carries the tenant.
CREATE TABLE IF NOT EXISTS meet_conversation_reads (
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    last_read_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (conversation_id, user_id)
);

-- Thread follow/mute is per user and per thread root.
CREATE TABLE IF NOT EXISTS meet_thread_follows (
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    thread_root_id UUID NOT NULL REFERENCES meet_conversation_messages(id) ON DELETE CASCADE,
    muted BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (conversation_id, user_id, thread_root_id)
);

-- One notification row per (message, mentioned member). The mention only
-- exists when resolution matched an active member, so a non-member can never
-- receive one; `read_at` clears it.
CREATE TABLE IF NOT EXISTS meet_mentions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    message_id UUID NOT NULL REFERENCES meet_conversation_messages(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    read_at TIMESTAMPTZ,
    UNIQUE (message_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_meet_mentions_unread
    ON meet_mentions (user_id, read_at);
