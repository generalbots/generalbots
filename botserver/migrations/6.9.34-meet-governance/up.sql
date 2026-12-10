-- #3152 — Meet governance: moderation, guest policy, retention/hold, audit
-- export, bot members and abuse controls.
--
-- Additive only. Existing rooms/channels/messages keep working and default to
-- the pre-#3152 behaviour (no hold, no slow mode, no guest domain restriction).

ALTER TABLE meet_conversations
    ADD COLUMN IF NOT EXISTS guests_allowed BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS guest_domains JSONB NOT NULL DEFAULT '[]'::jsonb,
    ADD COLUMN IF NOT EXISTS guest_access_expires_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS slow_mode_seconds INTEGER NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS block_attachments BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS block_links BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS legal_hold BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE meet_channels
    ADD COLUMN IF NOT EXISTS retention_days INTEGER,
    ADD COLUMN IF NOT EXISTS legal_hold BOOLEAN NOT NULL DEFAULT FALSE;

ALTER TABLE meet_conversation_members
    ADD COLUMN IF NOT EXISTS member_kind TEXT NOT NULL DEFAULT 'user',
    ADD COLUMN IF NOT EXISTS badge TEXT,
    ADD COLUMN IF NOT EXISTS bot_token_hash TEXT,
    ADD COLUMN IF NOT EXISTS guest_expires_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS muted_until TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS suspended_until TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS can_attach BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS can_link BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS moderation_reason TEXT,
    ADD COLUMN IF NOT EXISTS moderated_by UUID,
    ADD COLUMN IF NOT EXISTS moderated_at TIMESTAMPTZ;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'meet_conversation_members_kind_check'
    ) THEN
        ALTER TABLE meet_conversation_members
            ADD CONSTRAINT meet_conversation_members_kind_check
            CHECK (member_kind IN ('user', 'bot', 'app'));
    END IF;
END $$;

ALTER TABLE meet_conversation_messages
    ADD COLUMN IF NOT EXISTS sender_kind TEXT NOT NULL DEFAULT 'user',
    ADD COLUMN IF NOT EXISTS sender_badge TEXT,
    ADD COLUMN IF NOT EXISTS deleted_reason TEXT;

CREATE TABLE IF NOT EXISTS meet_moderation_reports (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    channel_id UUID REFERENCES meet_channels(id) ON DELETE SET NULL,
    message_id UUID REFERENCES meet_conversation_messages(id) ON DELETE SET NULL,
    reporter_id UUID NOT NULL,
    reason TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'open',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    resolved_by UUID,
    resolved_at TIMESTAMPTZ,
    CONSTRAINT meet_moderation_reports_status_check
        CHECK (status IN ('open', 'resolved', 'dismissed'))
);

CREATE INDEX IF NOT EXISTS idx_meet_moderation_reports_room
    ON meet_moderation_reports (conversation_id, status, created_at DESC);

CREATE TABLE IF NOT EXISTS meet_room_bans (
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    reason TEXT,
    blocked_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ,
    PRIMARY KEY (conversation_id, user_id)
);

CREATE INDEX IF NOT EXISTS idx_meet_room_bans_user
    ON meet_room_bans (user_id);
