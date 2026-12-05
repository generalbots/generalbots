-- #3223 — goal runs must execute real work; simulated progress is demo-only.
--
-- Before this migration a checkpoint advanced `last_value` by `step_value`
-- without doing anything, and wrote that fabricated number into the key result.
-- A run now either executes a program (`.gbdialog` tool) or reads a metric
-- source (#3216); fixed-step arithmetic survives only behind the explicit
-- demo flag.
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS program_ref TEXT;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS mode TEXT NOT NULL DEFAULT 'real';
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS auto_check_in BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS timeout_seconds INTEGER NOT NULL DEFAULT 120;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS reason TEXT;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS last_output TEXT;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS last_slot BIGINT;
ALTER TABLE goal_runs ADD COLUMN IF NOT EXISTS last_run_at TIMESTAMPTZ;

-- One checkpoint per scheduled slot: the runner claims a slot with a single
-- conditional UPDATE (`WHERE last_slot IS NULL OR last_slot < $2`), so two
-- ticks of the same slot cannot both write a check-in.

ALTER TABLE goal_runs DROP CONSTRAINT IF EXISTS goal_runs_mode_check;
ALTER TABLE goal_runs ADD CONSTRAINT goal_runs_mode_check
    CHECK (mode IN ('real', 'demo'));

-- System-actor check-ins are flagged so the UI can tell them apart from a
-- human filing the same number (epic #3222, decision 4).
ALTER TABLE okr_checkins ADD COLUMN IF NOT EXISTS source TEXT NOT NULL DEFAULT 'manual';

-- Retire simulation: every run that existed before this migration was a
-- fixed-step simulation, so it is paused instead of silently advancing a key
-- result. No value is rewritten.
DO $$
DECLARE retired integer;
BEGIN
    UPDATE goal_runs
       SET status = 'paused', reason = 'simulation_retired', updated_at = NOW()
     WHERE status = 'running';
    GET DIAGNOSTICS retired = ROW_COUNT;
    IF retired > 0 THEN
        RAISE NOTICE '#3223: paused % simulated goal run(s) with reason=simulation_retired', retired;
    END IF;
END $$;
