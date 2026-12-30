DROP INDEX IF EXISTS idx_calendar_events_recurrence_original;
DROP INDEX IF EXISTS idx_calendar_events_recurrence_id;
ALTER TABLE IF EXISTS calendar_events DROP COLUMN IF EXISTS recurrence_original_start;
ALTER TABLE IF EXISTS calendar_events DROP COLUMN IF EXISTS timezone;
