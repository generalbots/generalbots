DROP TABLE IF EXISTS meet_room_bans;
DROP TABLE IF EXISTS meet_moderation_reports;

ALTER TABLE meet_conversation_messages
    DROP COLUMN IF EXISTS deleted_reason,
    DROP COLUMN IF EXISTS sender_badge,
    DROP COLUMN IF EXISTS sender_kind;

ALTER TABLE meet_conversation_members
    DROP CONSTRAINT IF EXISTS meet_conversation_members_kind_check;
ALTER TABLE meet_conversation_members
    DROP COLUMN IF EXISTS moderated_at,
    DROP COLUMN IF EXISTS moderated_by,
    DROP COLUMN IF EXISTS moderation_reason,
    DROP COLUMN IF EXISTS can_link,
    DROP COLUMN IF EXISTS can_attach,
    DROP COLUMN IF EXISTS suspended_until,
    DROP COLUMN IF EXISTS muted_until,
    DROP COLUMN IF EXISTS guest_expires_at,
    DROP COLUMN IF EXISTS bot_token_hash,
    DROP COLUMN IF EXISTS badge,
    DROP COLUMN IF EXISTS member_kind;

ALTER TABLE meet_channels
    DROP COLUMN IF EXISTS legal_hold,
    DROP COLUMN IF EXISTS retention_days;

ALTER TABLE meet_conversations
    DROP COLUMN IF EXISTS legal_hold,
    DROP COLUMN IF EXISTS block_links,
    DROP COLUMN IF EXISTS block_attachments,
    DROP COLUMN IF EXISTS slow_mode_seconds,
    DROP COLUMN IF EXISTS guest_access_expires_at,
    DROP COLUMN IF EXISTS guest_domains,
    DROP COLUMN IF EXISTS guests_allowed;
