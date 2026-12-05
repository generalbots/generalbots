-- #3223 rollback. Simulated runs stay paused: restoring them to `running`
-- would bring back the fabricated-progress behaviour this migration retired.
ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_mode_check;

ALTER TABLE goal_runs DROP COLUMN IF EXISTS program_ref;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS mode;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS auto_check_in;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS timeout_seconds;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS reason;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS last_output;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS last_slot;
ALTER TABLE goal_runs DROP COLUMN IF EXISTS last_run_at;

ALTER TABLE okr_checkins DROP COLUMN IF EXISTS source;
