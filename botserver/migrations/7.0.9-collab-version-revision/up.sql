-- #3716 — tie each snapshot to the durable revision it represents.
--
-- `snapshot.rs` already commits under the per-resource advisory lock and checks
-- `base_version == current_version`; this column records that converged
-- revision on the version row so a snapshot can be matched to the shared
-- operation log after a restart or when history is listed. Legacy snapshots
-- keep NULL because their revision was never recorded.

ALTER TABLE collab_versions
    ADD COLUMN IF NOT EXISTS revision BIGINT;

CREATE INDEX IF NOT EXISTS idx_collab_versions_revision
    ON collab_versions (resource_type, resource_id, revision DESC)
    WHERE revision IS NOT NULL;
