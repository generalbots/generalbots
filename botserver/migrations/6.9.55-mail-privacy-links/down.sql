DROP TABLE IF EXISTS mail_thread_actions;
DROP TABLE IF EXISTS mail_thread_record_links;
DROP TABLE IF EXISTS sent_email_tracking_events;

ALTER TABLE sent_email_tracking
    DROP COLUMN IF EXISTS eligible_read_count,
    DROP COLUMN IF EXISTS last_activity_at,
    DROP COLUMN IF EXISTS revoked_at,
    DROP COLUMN IF EXISTS notify_opens,
    DROP COLUMN IF EXISTS notified_at,
    DROP COLUMN IF EXISTS public_origin;
