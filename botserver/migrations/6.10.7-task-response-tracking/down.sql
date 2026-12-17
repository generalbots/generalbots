DROP INDEX IF EXISTS idx_task_deadline_responses_task_reminder;

ALTER TABLE task_deadline_responses
    DROP COLUMN IF EXISTS reminder_id;

ALTER TABLE tasks
    DROP COLUMN IF EXISTS original_due_date;
