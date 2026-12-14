DROP INDEX IF EXISTS idx_user_notifications_unreviewed;
ALTER TABLE user_notifications DROP COLUMN IF EXISTS acted_at;
