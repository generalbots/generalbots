-- #3150 — Meet presence, notifications and read state.
--
-- Presence is real, never fabricated: only an explicit heartbeat (or an
-- explicit "offline" from the page that is closing) writes this table, and a
-- row whose `last_seen_at` is older than the presence TTL reads as `offline`.
-- `visible = FALSE` is the privacy switch: other people see the member as
-- offline and never see the last-seen timestamp.
CREATE TABLE IF NOT EXISTS meet_presence (
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    state TEXT NOT NULL DEFAULT 'online',
    visible BOOLEAN NOT NULL DEFAULT TRUE,
    last_seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT meet_presence_state_check CHECK (state IN ('online', 'away', 'busy', 'offline')),
    PRIMARY KEY (conversation_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_meet_presence_seen
    ON meet_presence (conversation_id, last_seen_at);

-- Per user, per room attention preference. `mentions` (the default) still
-- delivers mentions, replies to my message and replies in a thread I follow;
-- `all` adds every new room message; `muted` delivers nothing. A muted thread
-- (`meet_thread_follows.muted`) overrides every mode for that thread.
CREATE TABLE IF NOT EXISTS meet_notification_prefs (
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    mode TEXT NOT NULL DEFAULT 'mentions',
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT meet_notification_prefs_mode_check CHECK (mode IN ('all', 'mentions', 'muted')),
    PRIMARY KEY (conversation_id, user_id)
);

-- `meet_mentions` is the notification log: one row per (message, recipient) so
-- a single event can never notify twice. `kind` records why the recipient is
-- being told (`mention`, `reply`, `thread_reply`, `message`) without changing
-- that dedupe guarantee. Rows written before this migration are mentions.
ALTER TABLE meet_mentions
    ADD COLUMN IF NOT EXISTS kind TEXT NOT NULL DEFAULT 'mention';

UPDATE meet_mentions SET kind = 'mention' WHERE kind IS NULL OR kind = '';

CREATE INDEX IF NOT EXISTS idx_meet_mentions_conversation
    ON meet_mentions (conversation_id, user_id, read_at);
