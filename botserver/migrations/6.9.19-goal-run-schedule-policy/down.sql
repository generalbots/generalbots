-- #3225 rollback. Runs paused by the duplicate cleanup stay paused: restoring
-- two `running` runs for one key result would bring back the double-writer
-- behaviour the constraint exists to prevent.
DROP INDEX IF EXISTS goal_runs_one_active_per_key_result;

ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_max_failures_check;
ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_failure_count_check;
ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_cron_presence_check;
ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_schedule_mode_check;

ALTER TABLE goal_runs DROP COLUMN IF EXISTS max_failures;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS failure_count;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS cron_tz;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS cron;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS schedule_mode;
