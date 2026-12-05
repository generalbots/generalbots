-- #3226 — checkpoint ledger for goal runs.
--
-- Every scheduled slot a run actually attempts gets exactly one ledger row:
-- when it started, when it finished, the outcome of the attempt, the machine
-- reason, an output excerpt and the value the work reported. The ledger is the
-- execution journal the Runs tab and `GET /api/goals/runs/:id/checkpoints`
-- read; `goal_runs.last_output` only keeps the latest attempt.
--
-- `UNIQUE (run_id, slot)` is the database half of the duplicate-slot rule: a
-- second tick of the same slot cannot insert a second row, and `record` only
-- finishes a row that is still open, so it can never write a second check-in.
CREATE TABLE IF NOT EXISTS goal_run_checkpoints (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    run_id UUID NOT NULL REFERENCES goal_runs(id) ON DELETE CASCADE,
    slot BIGINT NOT NULL,
    started_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    finished_at TIMESTAMPTZ,
    outcome TEXT NOT NULL DEFAULT 'running',
    reason TEXT,
    output TEXT,
    value DOUBLE PRECISION,
    checkin_source TEXT,
    duration_ms BIGINT,
    CONSTRAINT goal_run_checkpoints_outcome_check CHECK (
        outcome IN ('running', 'succeeded', 'failed', 'paused', 'interrupted')
    ),
    CONSTRAINT goal_run_checkpoints_slot_unique UNIQUE (run_id, slot)
);

-- The read path is always "newest first for one run".
CREATE INDEX IF NOT EXISTS idx_goal_run_checkpoints_run
    ON goal_run_checkpoints (run_id, started_at DESC, slot DESC);

-- A crash between claim and record leaves the row open. The next claim closes
-- it as interrupted, so the ledger never accumulates silent `running` rows.
CREATE INDEX IF NOT EXISTS idx_goal_run_checkpoints_open
    ON goal_run_checkpoints (run_id)
    WHERE finished_at IS NULL;
