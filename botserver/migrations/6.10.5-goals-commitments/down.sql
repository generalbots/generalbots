-- #4280 — revert the approved commitment history and check-in definition link.
ALTER TABLE okr_checkins
    DROP COLUMN IF EXISTS commitment_revision;
DROP INDEX IF EXISTS idx_okr_commitment_revisions_objective;
DROP INDEX IF EXISTS idx_okr_commitment_revisions_scope;
DROP INDEX IF EXISTS idx_okr_commitment_revisions_key_result;
DROP TABLE IF EXISTS okr_commitment_revisions;
