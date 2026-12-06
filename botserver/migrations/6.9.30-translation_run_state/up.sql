-- #3096 — the run lifecycle of a translation job.
--
-- A job already existed (migration 6.9.11-translation_workspace) with a
-- workspace status: `draft` while the reviewer is working, `approved` once the
-- text is signed off. That axis says nothing about the engine, so the run state
-- lives in its own column and never overwrites the reviewer's decision:
--
--   queued -> running -> done
--     |          |
--     +----------+--> failed   (with a typed failure_code)
--     +----------+--> cancelled
--
-- `idempotency_key` is the fingerprint of a start request (owner, text, target,
-- mode and terminology). The partial unique index makes the same request answer
-- the job it already started instead of translating — and charging — twice; the
-- empty default is excluded so an older row cannot collide with another.
--
-- The module reads this table through raw SQL, so no `table!` is declared
-- outside `botschema` (#1497).

ALTER TABLE translation_jobs
    ADD COLUMN IF NOT EXISTS state VARCHAR(16) NOT NULL DEFAULT 'queued',
    ADD COLUMN IF NOT EXISTS mode VARCHAR(16) NOT NULL DEFAULT 'fast',
    ADD COLUMN IF NOT EXISTS idempotency_key VARCHAR(64) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS failure_code VARCHAR(48) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS failure_message TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS started_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS finished_at TIMESTAMPTZ;

CREATE UNIQUE INDEX IF NOT EXISTS idx_translation_jobs_idempotency
    ON translation_jobs (owner_id, idempotency_key)
    WHERE idempotency_key <> '';

-- A status request reads the newest job of an owner first.
CREATE INDEX IF NOT EXISTS idx_translation_jobs_owner_state
    ON translation_jobs (owner_id, state, updated_at DESC);

-- Jobs that existed before this migration already hold their text, so they are
-- `done` rather than forever `queued`: nothing would ever run them again.
UPDATE translation_jobs
   SET state = 'done', finished_at = updated_at
 WHERE current_version > 0 OR status = 'approved';
