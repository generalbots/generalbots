-- #3096 — removes the run lifecycle added by 6.9.30-translation_run_state.
-- The jobs, segments, versions and glossaries stay: only the run state goes.

DROP INDEX IF EXISTS idx_translation_jobs_owner_state;
DROP INDEX IF EXISTS idx_translation_jobs_idempotency;

ALTER TABLE translation_jobs
    DROP COLUMN IF EXISTS state,
    DROP COLUMN IF EXISTS mode,
    DROP COLUMN IF EXISTS idempotency_key,
    DROP COLUMN IF EXISTS failure_code,
    DROP COLUMN IF EXISTS failure_message,
    DROP COLUMN IF EXISTS started_at,
    DROP COLUMN IF EXISTS finished_at;
