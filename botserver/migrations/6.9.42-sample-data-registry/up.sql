-- #3382 — reversible branch-scoped sample data.
--
-- Every row written by the `sampledata` CLI is recorded here. The ledger is
-- the only source of truth for cleanup: `disable` deletes a business row only
-- when it is registered here, never by scanning a table for guessable names.
-- `row_hash` is the md5 of `to_jsonb(row)` at seed time, so an edited row is
-- reported as a conflict instead of being silently deleted.

CREATE TABLE IF NOT EXISTS sample_data_runs (
    id UUID PRIMARY KEY,
    marker TEXT NOT NULL,
    branch_id UUID NOT NULL,
    status TEXT NOT NULL DEFAULT 'enabled',
    banner TEXT NOT NULL DEFAULT '',
    enabled_by TEXT NOT NULL DEFAULT 'cli',
    disabled_by TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (marker, branch_id)
);

CREATE TABLE IF NOT EXISTS sample_data_objects (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    marker TEXT NOT NULL,
    seed_run UUID NOT NULL REFERENCES sample_data_runs(id) ON DELETE CASCADE,
    branch_id UUID NOT NULL,
    module TEXT NOT NULL,
    table_name TEXT NOT NULL,
    row_id UUID NOT NULL,
    row_hash TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (table_name, row_id)
);

CREATE INDEX IF NOT EXISTS idx_sample_data_objects_branch
    ON sample_data_objects (marker, branch_id);
CREATE INDEX IF NOT EXISTS idx_sample_data_objects_run
    ON sample_data_objects (seed_run);
