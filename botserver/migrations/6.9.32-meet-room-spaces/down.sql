-- Reverse #3147. The audit and invite tables are dropped with the room-space
-- columns; existing room rows keep their name/description/is_private data.
DROP TABLE IF EXISTS meet_room_audit;
DROP TABLE IF EXISTS meet_room_invites;
DROP TABLE IF EXISTS meet_room_join_requests;

ALTER TABLE meet_conversations
    DROP CONSTRAINT IF EXISTS meet_conversations_visibility_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_join_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_post_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_invite_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_channel_policy_check,
    DROP CONSTRAINT IF EXISTS meet_conversations_notification_default_check;

DROP INDEX IF EXISTS idx_meet_room_audit_room;
DROP INDEX IF EXISTS idx_meet_room_invites_room;
DROP INDEX IF EXISTS idx_meet_room_join_requests_room;
DROP INDEX IF EXISTS idx_meet_conversations_name;
DROP INDEX IF EXISTS idx_meet_conversations_discover;
DROP INDEX IF EXISTS idx_meet_conversations_slug;

ALTER TABLE meet_conversations
    DROP COLUMN IF EXISTS notification_default,
    DROP COLUMN IF EXISTS retention_days,
    DROP COLUMN IF EXISTS channel_policy,
    DROP COLUMN IF EXISTS invite_policy,
    DROP COLUMN IF EXISTS post_policy,
    DROP COLUMN IF EXISTS deleted_at,
    DROP COLUMN IF EXISTS archived_at,
    DROP COLUMN IF EXISTS owner_id,
    DROP COLUMN IF EXISTS default_channel,
    DROP COLUMN IF EXISTS join_policy,
    DROP COLUMN IF EXISTS visibility,
    DROP COLUMN IF EXISTS color,
    DROP COLUMN IF EXISTS icon,
    DROP COLUMN IF EXISTS slug;
