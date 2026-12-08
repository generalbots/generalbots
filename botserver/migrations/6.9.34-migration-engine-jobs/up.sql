CREATE TABLE IF NOT EXISTS migration_jobs (
    id uuid PRIMARY KEY,
    org_id uuid NOT NULL,
    branch_id uuid NOT NULL,
    payload jsonb NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS migration_jobs_tenant_idx ON migration_jobs (org_id, branch_id, created_at DESC);

CREATE TABLE IF NOT EXISTS migration_items (
    job_id uuid NOT NULL REFERENCES migration_jobs(id) ON DELETE CASCADE,
    surface text NOT NULL,
    source_id text NOT NULL,
    payload jsonb NOT NULL,
    PRIMARY KEY(job_id, surface, source_id)
);

CREATE TABLE IF NOT EXISTS migration_checkpoints (
    job_id uuid NOT NULL REFERENCES migration_jobs(id) ON DELETE CASCADE,
    surface text NOT NULL,
    payload jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY(job_id, surface)
);

CREATE TABLE IF NOT EXISTS migration_reports (
    job_id uuid PRIMARY KEY REFERENCES migration_jobs(id) ON DELETE CASCADE,
    payload jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS migration_identity_map (
    job_id uuid NOT NULL REFERENCES migration_jobs(id) ON DELETE CASCADE,
    source_id text NOT NULL,
    payload jsonb NOT NULL,
    PRIMARY KEY(job_id, source_id)
);
