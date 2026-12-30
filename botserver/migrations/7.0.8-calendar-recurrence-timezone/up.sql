-- #3680 — recurring-event exceptions and the timezone the event was recorded in.
-- A per-instance override is a child row pointing at its series through the
-- existing recurrence_id column and identifying the affected occurrence with
-- recurrence_original_start. Existing rows stay valid (both columns nullable).
ALTER TABLE IF EXISTS calendar_events ADD COLUMN IF NOT EXISTS timezone VARCHAR(100);
ALTER TABLE IF EXISTS calendar_events ADD COLUMN IF NOT EXISTS recurrence_original_start TIMESTAMPTZ;
CREATE INDEX IF NOT EXISTS idx_calendar_events_recurrence_id
    ON calendar_events(recurrence_id) WHERE recurrence_id IS NOT NULL;
CREATE UNIQUE INDEX IF NOT EXISTS idx_calendar_events_recurrence_original
    ON calendar_events(recurrence_id, recurrence_original_start)
    WHERE recurrence_id IS NOT NULL AND recurrence_original_start IS NOT NULL;
