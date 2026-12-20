-- #4546/#4559/#4562/#4570: additive runtime tables/columns for durable workers,
-- payload-carrying jobs and shared auth key versions.

ALTER TABLE scale_jobs
    ADD COLUMN IF NOT EXISTS payload JSONB NOT NULL DEFAULT '{}'::jsonb;

ALTER TABLE scale_sessions
    ADD COLUMN IF NOT EXISTS email TEXT NOT NULL DEFAULT '';
ALTER TABLE scale_sessions
    ADD COLUMN IF NOT EXISTS username TEXT NOT NULL DEFAULT '';

ALTER TABLE scale_hosts
    ADD COLUMN IF NOT EXISTS auth_token_hash TEXT NOT NULL DEFAULT '';

CREATE TABLE IF NOT EXISTS scale_workers (
    worker_id TEXT PRIMARY KEY,
    role TEXT NOT NULL,
    replica_id TEXT NOT NULL,
    capabilities JSONB NOT NULL DEFAULT '[]'::jsonb,
    active_jobs INTEGER NOT NULL DEFAULT 0,
    version TEXT NOT NULL DEFAULT '',
    state TEXT NOT NULL DEFAULT 'ready',
    last_heartbeat_ms BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_scale_workers_role
    ON scale_workers (role, last_heartbeat_ms);

CREATE TABLE IF NOT EXISTS scale_auth_keys (
    version INTEGER PRIMARY KEY,
    accepted BOOLEAN NOT NULL DEFAULT TRUE,
    required BOOLEAN NOT NULL DEFAULT FALSE,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
INSERT INTO scale_auth_keys (version, accepted, required)
VALUES (1, TRUE, TRUE)
ON CONFLICT (version) DO NOTHING;

CREATE TABLE IF NOT EXISTS scale_enrollment_tokens (
    token_hash TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL,
    expires_at_ms BIGINT NOT NULL,
    used_at_ms BIGINT,
    revoked BOOLEAN NOT NULL DEFAULT FALSE,
    created_by TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS scale_job_results (
    job_id TEXT PRIMARY KEY REFERENCES scale_jobs(job_id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    result_ref TEXT NOT NULL,
    output JSONB NOT NULL DEFAULT '{}'::jsonb,
    completed_at_ms BIGINT NOT NULL
);
