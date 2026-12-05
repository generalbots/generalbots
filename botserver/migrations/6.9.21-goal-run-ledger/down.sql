-- #3226 rollback. The ledger is derived evidence of past attempts, not state a
-- run needs to continue: dropping it loses history only. `goal_runs.last_output`
-- and the check-ins written by the run stay untouched.
DROP INDEX IF EXISTS idx_goal_run_checkpoints_open;
DROP INDEX IF EXISTS idx_goal_run_checkpoints_run;
DROP TABLE IF EXISTS goal_run_checkpoints;
