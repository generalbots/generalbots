-- #3148 — Channels inside Meet rooms.
--
-- A channel is a topic stream inside a persistent room. Messages, read markers
-- and calls gain a channel id; existing rows are backfilled to the room's
-- automatically-created `general` channel so no history is lost.

CREATE TABLE IF NOT EXISTS meet_channels (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    room_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    name VARCHAR(120) NOT NULL,
    slug TEXT NOT NULL,
    topic TEXT,
    is_private BOOLEAN NOT NULL DEFAULT FALSE,
    posting_policy TEXT NOT NULL DEFAULT 'everyone',
    position INTEGER NOT NULL DEFAULT 0,
    is_default BOOLEAN NOT NULL DEFAULT FALSE,
    archived_at TIMESTAMPTZ,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT meet_channels_posting_policy_check
        CHECK (posting_policy IN ('everyone', 'moderator'))
);

-- Slugs are unique inside a room, never across rooms: two rooms may both have
-- a `project-x` channel.
CREATE UNIQUE INDEX IF NOT EXISTS idx_meet_channels_room_slug
    ON meet_channels (room_id, lower(slug));
-- Exactly one default (`general`) channel per room.
CREATE UNIQUE INDEX IF NOT EXISTS idx_meet_channels_one_default
    ON meet_channels (room_id) WHERE is_default;
CREATE INDEX IF NOT EXISTS idx_meet_channels_room_position
    ON meet_channels (room_id, position, created_at);

CREATE TABLE IF NOT EXISTS meet_channel_members (
    channel_id UUID NOT NULL REFERENCES meet_channels(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    role TEXT NOT NULL DEFAULT 'member',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (channel_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_meet_channel_members_user
    ON meet_channel_members (user_id);

-- Per-channel read marker. The room-wide marker stays for the room list; this
-- table drives the channel badges without changing the existing row shape.
CREATE TABLE IF NOT EXISTS meet_channel_reads (
    channel_id UUID NOT NULL REFERENCES meet_channels(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    last_read_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (channel_id, user_id)
);

-- Every existing room gets `general`; it is the default and cannot be deleted.
INSERT INTO meet_channels (room_id, name, slug, topic, is_private, posting_policy,
                           position, is_default, created_by)
SELECT c.id, 'general', 'general',
       CASE WHEN c.description IS NULL THEN 'General conversation'
            ELSE c.description END,
       FALSE, 'everyone', 0, TRUE, c.owner_id
FROM meet_conversations c
WHERE NOT EXISTS (SELECT 1 FROM meet_channels ch WHERE ch.room_id = c.id);

ALTER TABLE meet_conversation_messages
    ADD COLUMN IF NOT EXISTS channel_id UUID REFERENCES meet_channels(id) ON DELETE SET NULL;

UPDATE meet_conversation_messages m
SET channel_id = ch.id
FROM meet_channels ch
WHERE ch.room_id = m.conversation_id AND ch.is_default AND m.channel_id IS NULL;

CREATE INDEX IF NOT EXISTS idx_meet_conv_messages_channel
    ON meet_conversation_messages (channel_id, created_at);

ALTER TABLE meet_conversation_calls
    ADD COLUMN IF NOT EXISTS channel_id UUID REFERENCES meet_channels(id) ON DELETE SET NULL;

UPDATE meet_conversation_calls c
SET channel_id = ch.id
FROM meet_channels ch
WHERE ch.room_id = c.conversation_id AND ch.is_default AND c.channel_id IS NULL;

CREATE INDEX IF NOT EXISTS idx_meet_conv_calls_channel
    ON meet_conversation_calls (channel_id, started_at DESC);

-- The call-space runtime table is created by the feature itself, so only alter
-- it when it already exists.
DO $$
BEGIN
    IF to_regclass('public.meet_call_spaces') IS NOT NULL THEN
        ALTER TABLE meet_call_spaces
            ADD COLUMN IF NOT EXISTS channel_id UUID;
    END IF;
END $$;
