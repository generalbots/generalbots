-- #3250 — custom and rolling OKR periods plus the cycle rollover.
--
-- Until now a period was free text on `okr_objectives.period` (plus the two
-- optional bounds) with fixed presets in the form. Nothing could describe a
-- custom range (Aug 15 – Nov 30), nothing could derive a moving window at read
-- time, and nothing could roll a cycle into the next one. Three additive tables
-- close that gap without touching any existing row:
--
--   okr_periods          the registry: one row per custom or rolling period,
--                        keyed by an immutable `period_key` per workspace.
--   okr_objective_carry  the per-objective opt-in flag a rollover reads. It
--                        lives apart from `okr_objectives` so this migration
--                        alters no objective column and every existing row
--                        keeps exactly the behaviour it had (no carry).
--   okr_period_rolls     one link per (source objective, target period). The
--                        unique constraint is what makes rolling twice
--                        idempotent: the second run reports `already_carried`
--                        instead of duplicating the cycle.
--
-- History is never rewritten: a rollover inserts new rows in the next period
-- and leaves the source objective, its key results and its check-ins intact.
CREATE TABLE IF NOT EXISTS okr_periods (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    -- Immutable after creation (the API refuses a key change with a typed 409).
    period_key VARCHAR(50) NOT NULL,
    label VARCHAR(200) NOT NULL,
    -- `custom` (start/end are authoritative) or `rolling` (start/end are
    -- recomputed from `rule` at read time; the stored pair is the snapshot the
    -- row was created with).
    source VARCHAR(20) NOT NULL DEFAULT 'custom',
    -- Canonical rolling spec (`rolling:month`, `rolling:quarter`,
    -- `rolling:weeks:13`, `rolling:days:90`). NULL for a custom period.
    rule VARCHAR(50),
    start_date DATE NOT NULL,
    end_date DATE NOT NULL,
    -- IANA zone the calendar is read in. Dates are calendar dates, so a DST
    -- transition can never shift them; the zone decides *which* calendar day
    -- is "today" when a rolling window is derived.
    timezone VARCHAR(64) NOT NULL DEFAULT 'UTC',
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT okr_periods_key_unique UNIQUE (org_id, branch_id, period_key),
    CONSTRAINT okr_periods_source_check CHECK (source IN ('custom', 'rolling')),
    CONSTRAINT okr_periods_range_check CHECK (start_date < end_date),
    CONSTRAINT okr_periods_rule_check CHECK (
        (source = 'custom' AND rule IS NULL)
        OR (source = 'rolling' AND rule IS NOT NULL)
    )
);

-- The list reads one workspace; the overlap check reads the same slice.
CREATE INDEX IF NOT EXISTS idx_okr_periods_scope
    ON okr_periods (org_id, branch_id, start_date, end_date);

CREATE TABLE IF NOT EXISTS okr_objective_carry (
    objective_id UUID PRIMARY KEY REFERENCES okr_objectives(id) ON DELETE CASCADE,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    -- Absent row means "does not opt in"; the rollover only carries opt-ins
    -- (or an explicit selection passed by the caller).
    carry_over BOOLEAN NOT NULL DEFAULT FALSE,
    updated_by UUID,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_okr_objective_carry_scope
    ON okr_objective_carry (org_id, branch_id, carry_over);

CREATE TABLE IF NOT EXISTS okr_period_rolls (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    source_objective_id UUID NOT NULL REFERENCES okr_objectives(id) ON DELETE CASCADE,
    target_objective_id UUID NOT NULL REFERENCES okr_objectives(id) ON DELETE CASCADE,
    from_period VARCHAR(50) NOT NULL,
    to_period VARCHAR(50) NOT NULL,
    rolled_by UUID,
    rolled_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    -- One carried objective per target period: the second roll of the same
    -- cycle finds the link and reports `already_carried`.
    CONSTRAINT okr_period_rolls_once UNIQUE (source_objective_id, to_period)
);

CREATE INDEX IF NOT EXISTS idx_okr_period_rolls_target
    ON okr_period_rolls (org_id, branch_id, to_period);
