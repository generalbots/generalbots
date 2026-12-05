DROP INDEX IF EXISTS idx_meet_mentions_conversation;
ALTER TABLE meet_mentions DROP COLUMN IF EXISTS kind;
DROP TABLE IF EXISTS meet_notification_prefs;
DROP INDEX IF EXISTS idx_meet_presence_seen;
DROP TABLE IF EXISTS meet_presence;
