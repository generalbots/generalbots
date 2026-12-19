DROP TABLE IF EXISTS task_deadline_events;
DROP TABLE IF EXISTS task_deadline_responses;
DROP TABLE IF EXISTS task_reminder_jobs;
DROP TABLE IF EXISTS task_reminder_policies;

DROP INDEX IF EXISTS idx_tasks_due_revision;

ALTER TABLE tasks
    DROP COLUMN IF EXISTS due_revision,
    DROP COLUMN IF EXISTS due_date_only,
    DROP COLUMN IF EXISTS due_timezone,
    DROP COLUMN IF EXISTS due_all_day;
