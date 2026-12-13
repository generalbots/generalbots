-- #3603 — separate delivered, seen and acted-on notification state.
--
-- `created_at` is the delivery timestamp and the unique index
-- (user_id, kind, resource_type, resource_id) is the delivery deduplication:
-- a re-share updates nothing and therefore never announces twice.
--
-- `read_at` was written as soon as a transient toast appeared, which is not
-- evidence that the recipient reviewed the item. It now means "seen" and is
-- written only by an explicit mark-read/seen action. `acted_at` records that
-- the recipient followed the item's action; it is never cleared by
-- mark-unread, so a resolved request cannot repeat its original action.
ALTER TABLE user_notifications
    ADD COLUMN IF NOT EXISTS acted_at TIMESTAMPTZ;

-- Badge count = delivered and still unreviewed (neither seen nor acted).
CREATE INDEX IF NOT EXISTS idx_user_notifications_unreviewed
    ON user_notifications (user_id, created_at DESC)
    WHERE read_at IS NULL AND acted_at IS NULL;
