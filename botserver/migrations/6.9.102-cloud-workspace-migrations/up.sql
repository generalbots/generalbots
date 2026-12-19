-- #4237 — recoverable Private Cloud migration for a Standard workspace.
--
-- A job row stores the complete state machine document (manifest, review,
-- approvals, checkpoints, write fence, verification, billing alignment, audit).
-- No direct secret value is stored: credential bindings carry secret-store
-- references only. Manifests are immutable rows; audit events are append-only.
CREATE TABLE IF NOT EXISTS cloud_workspace_migrations (
    id UUID PRIMARY KEY,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    workspace_id UUID NOT NULL REFERENCES cloud_workspaces(id) ON DELETE CASCADE,
    plan_revision TEXT NOT NULL,
    phase TEXT NOT NULL DEFAULT 'draft' CHECK (phase IN (
        'draft', 'approved', 'rehearsing', 'rehearsal_failed', 'rehearsed',
        'ready_for_cutover', 'cutover_live', 'accepted', 'rolled_back',
        'decommissioned'
    )),
    paused BOOLEAN NOT NULL DEFAULT FALSE,
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cloud_workspace_migrations_scope
    ON cloud_workspace_migrations (org_id, branch_id, workspace_id, created_at DESC);

-- No two live/rehearsal jobs may target the same workspace.
CREATE UNIQUE INDEX IF NOT EXISTS idx_cloud_workspace_migrations_single_active
    ON cloud_workspace_migrations (workspace_id)
    WHERE phase IN (
        'approved', 'rehearsing', 'rehearsal_failed', 'rehearsed',
        'ready_for_cutover', 'cutover_live', 'accepted'
    );

CREATE TABLE IF NOT EXISTS cloud_workspace_migration_manifests (
    job_id UUID NOT NULL REFERENCES cloud_workspace_migrations(id) ON DELETE CASCADE,
    sha256 TEXT NOT NULL,
    manifest JSONB NOT NULL CHECK (jsonb_typeof(manifest) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (job_id, sha256)
);

CREATE OR REPLACE FUNCTION cloud_workspace_migration_manifest_immutable()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'cloud_workspace_migration_manifests rows are immutable';
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_cloud_workspace_migration_manifests_immutable
    ON cloud_workspace_migration_manifests;
CREATE TRIGGER trg_cloud_workspace_migration_manifests_immutable
    BEFORE UPDATE ON cloud_workspace_migration_manifests
    FOR EACH ROW EXECUTE FUNCTION cloud_workspace_migration_manifest_immutable();

CREATE TABLE IF NOT EXISTS cloud_workspace_migration_checkpoints (
    job_id UUID NOT NULL REFERENCES cloud_workspace_migrations(id) ON DELETE CASCADE,
    step TEXT NOT NULL,
    input_digest TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN (
        'pending', 'in_progress', 'completed', 'failed'
    )),
    result_digest TEXT,
    items_completed BIGINT NOT NULL DEFAULT 0,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (job_id, step, input_digest)
);

CREATE TABLE IF NOT EXISTS cloud_workspace_migration_events (
    id UUID PRIMARY KEY,
    job_id UUID NOT NULL REFERENCES cloud_workspace_migrations(id) ON DELETE CASCADE,
    actor_id UUID NOT NULL,
    action TEXT NOT NULL,
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE OR REPLACE FUNCTION cloud_workspace_migration_event_append_only()
RETURNS TRIGGER AS $$
BEGIN
    RAISE EXCEPTION 'cloud_workspace_migration_events is append-only';
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_cloud_workspace_migration_events_append_only
    ON cloud_workspace_migration_events;
CREATE TRIGGER trg_cloud_workspace_migration_events_append_only
    BEFORE UPDATE ON cloud_workspace_migration_events
    FOR EACH ROW EXECUTE FUNCTION cloud_workspace_migration_event_append_only();

CREATE INDEX IF NOT EXISTS idx_cloud_workspace_migration_events_job
    ON cloud_workspace_migration_events (job_id, created_at ASC);
