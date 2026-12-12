-- #3325 — legacy XRM inventory, dry-run snapshots and the hard cutover gate.
-- Runs are immutable: each inventory / dry-run / verification snapshot is one
-- row with its own SHA-256, so a report can always be re-read exactly as it was
-- produced. Nothing here stores a DSN, a credential, an e-mail or a phone.

CREATE TABLE IF NOT EXISTS migration_runs (
    id uuid PRIMARY KEY,
    job_id uuid NOT NULL REFERENCES migration_jobs(id) ON DELETE CASCADE,
    org_id uuid NOT NULL,
    branch_id uuid NOT NULL,
    kind text NOT NULL,
    snapshot_id text,
    map_version integer,
    counts jsonb NOT NULL DEFAULT '{}'::jsonb,
    checksums jsonb NOT NULL DEFAULT '{}'::jsonb,
    report jsonb NOT NULL CHECK (jsonb_typeof(report) = 'object'),
    report_sha256 text NOT NULL,
    created_by uuid NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS migration_runs_job_kind_idx
    ON migration_runs (job_id, kind, created_at DESC);

CREATE INDEX IF NOT EXISTS migration_runs_tenant_idx
    ON migration_runs (org_id, branch_id, created_at DESC);

CREATE TABLE IF NOT EXISTS migration_approvals (
    job_id uuid NOT NULL REFERENCES migration_jobs(id) ON DELETE CASCADE,
    approver_id uuid NOT NULL,
    approver_email text NOT NULL,
    role text NOT NULL,
    decision text NOT NULL,
    note text,
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (job_id, approver_id)
);

CREATE TABLE IF NOT EXISTS migration_cutover (
    job_id uuid PRIMARY KEY REFERENCES migration_jobs(id) ON DELETE CASCADE,
    org_id uuid NOT NULL,
    branch_id uuid NOT NULL,
    state text NOT NULL DEFAULT 'open',
    freeze_state text NOT NULL DEFAULT 'unfrozen',
    cutoff_at timestamptz,
    source_writable boolean NOT NULL DEFAULT true,
    delta jsonb NOT NULL DEFAULT '{}'::jsonb,
    switch jsonb NOT NULL DEFAULT '{}'::jsonb,
    verification jsonb NOT NULL DEFAULT '{}'::jsonb,
    rollback jsonb NOT NULL DEFAULT '{}'::jsonb,
    decommission jsonb NOT NULL DEFAULT '{}'::jsonb,
    updated_by uuid,
    updated_at timestamptz NOT NULL DEFAULT now()
);
