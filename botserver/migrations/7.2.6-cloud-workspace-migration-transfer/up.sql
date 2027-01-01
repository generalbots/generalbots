-- #4237 — durable migration backup and destination-copy ledgers.
--
-- Backup references and destination copies are real database rows, not
-- caller-supplied digests: rehearsal restores the stored manifest, copy steps
-- write the destination ledger, verification compares against it, and rollback
-- compares the retained source manifest with the actual destination ledger.
CREATE TABLE IF NOT EXISTS cloud_workspace_migration_backups (
    id UUID PRIMARY KEY,
    job_id UUID NOT NULL REFERENCES cloud_workspace_migrations (id) ON DELETE CASCADE,
    sha256 TEXT NOT NULL,
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cloud_workspace_migration_backups_job
    ON cloud_workspace_migration_backups (job_id, created_at DESC);

CREATE TABLE IF NOT EXISTS cloud_workspace_migration_copies (
    job_id UUID NOT NULL REFERENCES cloud_workspace_migrations (id) ON DELETE CASCADE,
    item_key TEXT NOT NULL,
    destination_org_id UUID NOT NULL,
    destination_branch_id UUID NOT NULL,
    destination_workspace_id UUID NOT NULL,
    digest TEXT NOT NULL,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    copied_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (job_id, item_key)
);

CREATE INDEX IF NOT EXISTS idx_cloud_workspace_migration_copies_dest
    ON cloud_workspace_migration_copies
       (job_id, destination_org_id, destination_branch_id, destination_workspace_id);
