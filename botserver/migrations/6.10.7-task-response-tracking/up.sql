-- #4304 — owner replies, blockers and revised ETAs.
-- Keep the original commitment when an accepted ETA moves the committed
-- deadline, and bind each response to the exact delivered reminder.

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS original_due_date TIMESTAMPTZ;

UPDATE tasks
SET original_due_date = due_date
WHERE original_due_date IS NULL AND due_date IS NOT NULL;

ALTER TABLE task_deadline_responses
    ADD COLUMN IF NOT EXISTS reminder_id UUID REFERENCES task_reminder_jobs(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_task_deadline_responses_task_reminder
    ON task_deadline_responses (task_id, reminder_id);
