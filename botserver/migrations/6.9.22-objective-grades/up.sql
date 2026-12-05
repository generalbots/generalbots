-- #3248 — OKR grading and scoring.
--
-- The objective score is *derived* from its key results on every read, so it is
-- never stored; only the human decisions survive. One row per
-- (objective, period) keeps three facts the numbers cannot reconstruct:
--
--   * a manual score override and its justification (`override_*`),
--   * a manual status override and its justification (`status_*`),
--   * the grade pinned when the period closed (`pinned_*`). Because the row is
--     keyed by period, the next period gets its own row and a closed grade can
--     never be rewritten by the new cycle.
--
-- Both numbers are 0–1, matching the score the API publishes.
CREATE TABLE IF NOT EXISTS okr_objective_grades (
    objective_id UUID NOT NULL REFERENCES okr_objectives(id) ON DELETE CASCADE,
    period VARCHAR(50) NOT NULL,
    org_id UUID NOT NULL,
    bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    score_override NUMERIC(6, 4)
        CHECK (score_override IS NULL OR (score_override >= 0 AND score_override <= 1)),
    override_reason TEXT,
    override_by UUID,
    override_at TIMESTAMPTZ,
    status_override VARCHAR(50),
    status_reason TEXT,
    status_by UUID,
    status_at TIMESTAMPTZ,
    pinned_grade NUMERIC(6, 4)
        CHECK (pinned_grade IS NULL OR (pinned_grade >= 0 AND pinned_grade <= 1)),
    pinned_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (objective_id, period)
);

-- Every grade read is branch scoped, like the rest of the goals tables.
CREATE INDEX IF NOT EXISTS idx_okr_objective_grades_branch
    ON okr_objective_grades (branch_id);
