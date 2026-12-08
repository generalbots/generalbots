-- #3224 — bind each real goal run to the approved program revision.
-- NULL is intentionally fail-closed: legacy runs must be rebound before they
-- can execute a repository program.
ALTER TABLE goal_runs
    ADD COLUMN IF NOT EXISTS program_content_hash TEXT;
