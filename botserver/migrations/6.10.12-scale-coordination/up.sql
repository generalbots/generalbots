-- #4546 scale coordination: additive, mixed-version-safe tables for distributed
-- roles. Existing single-machine tables and formats remain untouched.

CREATE TABLE IF NOT EXISTS scale_event_log (
    event_id TEXT PRIMARY KEY,
    event_type TEXT NOT NULL,
    schema_version INTEGER NOT NULL DEFAULT 1,
    tenant_id TEXT NOT NULL,
    stream_id TEXT NOT NULL,
    sequence BIGINT NOT NULL,
    occurred_at_ms BIGINT NOT NULL,
    causation_id TEXT,
    correlation_id TEXT,
    idempotency_key TEXT,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    published_at TIMESTAMPTZ,
    attempts INTEGER NOT NULL DEFAULT 0,
    claim_owner TEXT,
    claim_expires_at TIMESTAMPTZ,
    next_attempt_at TIMESTAMPTZ
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_scale_event_stream_sequence
    ON scale_event_log (tenant_id, stream_id, sequence);
CREATE UNIQUE INDEX IF NOT EXISTS idx_scale_event_stream_idempotency
    ON scale_event_log (tenant_id, stream_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_scale_event_pending
    ON scale_event_log (published_at, next_attempt_at);

CREATE TABLE IF NOT EXISTS scale_sessions (
    session_id TEXT PRIMARY KEY,
    user_id TEXT NOT NULL,
    tenant_id TEXT NOT NULL,
    roles JSONB NOT NULL DEFAULT '[]'::jsonb,
    issued_at_ms BIGINT NOT NULL,
    expires_at_ms BIGINT NOT NULL,
    key_version INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX IF NOT EXISTS idx_scale_sessions_tenant_user
    ON scale_sessions (tenant_id, user_id);

CREATE TABLE IF NOT EXISTS scale_revocations (
    token_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    expires_at_ms BIGINT NOT NULL,
    revoked_at_ms BIGINT NOT NULL
);

CREATE TABLE IF NOT EXISTS scale_csrf_tokens (
    session_id TEXT PRIMARY KEY,
    token_hash TEXT NOT NULL,
    tenant_id TEXT NOT NULL,
    expires_at_ms BIGINT NOT NULL,
    key_version INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE IF NOT EXISTS scale_rate_limits (
    tenant_id TEXT NOT NULL,
    identity TEXT NOT NULL,
    route TEXT NOT NULL,
    window_start_ms BIGINT NOT NULL,
    counter INTEGER NOT NULL DEFAULT 0,
    expires_at_ms BIGINT NOT NULL,
    PRIMARY KEY (tenant_id, identity, route, window_start_ms)
);

CREATE TABLE IF NOT EXISTS scale_subscriptions (
    connection_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    thread_id TEXT NOT NULL,
    replica_id TEXT NOT NULL,
    generation BIGINT NOT NULL,
    expires_at_ms BIGINT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_scale_subscriptions_thread
    ON scale_subscriptions (tenant_id, thread_id, expires_at_ms);

CREATE TABLE IF NOT EXISTS scale_jobs (
    job_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    role TEXT NOT NULL,
    occurrence_key TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'queued',
    generation BIGINT NOT NULL DEFAULT 0,
    lease_owner TEXT,
    lease_expires_at_ms BIGINT,
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 5,
    next_attempt_at_ms BIGINT NOT NULL DEFAULT 0,
    idempotency_key TEXT NOT NULL,
    outcome TEXT,
    result_ref TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_scale_jobs_occurrence
    ON scale_jobs (occurrence_key);
CREATE UNIQUE INDEX IF NOT EXISTS idx_scale_jobs_idempotency
    ON scale_jobs (idempotency_key);
CREATE INDEX IF NOT EXISTS idx_scale_jobs_claim
    ON scale_jobs (role, state, next_attempt_at_ms, lease_expires_at_ms);

CREATE TABLE IF NOT EXISTS scale_job_attempts (
    attempt_id BIGSERIAL PRIMARY KEY,
    job_id TEXT NOT NULL REFERENCES scale_jobs(job_id) ON DELETE CASCADE,
    owner TEXT NOT NULL,
    generation BIGINT NOT NULL,
    started_at_ms BIGINT NOT NULL,
    finished_at_ms BIGINT,
    status TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS scale_hosts (
    host_id TEXT PRIMARY KEY,
    address TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'ready',
    cpu_millicores_total INTEGER NOT NULL DEFAULT 0,
    cpu_millicores_used INTEGER NOT NULL DEFAULT 0,
    memory_mb_total BIGINT NOT NULL DEFAULT 0,
    memory_mb_used BIGINT NOT NULL DEFAULT 0,
    disk_mb_total BIGINT NOT NULL DEFAULT 0,
    disk_mb_used BIGINT NOT NULL DEFAULT 0,
    active_vms INTEGER NOT NULL DEFAULT 0,
    max_vms INTEGER NOT NULL DEFAULT 0,
    labels JSONB NOT NULL DEFAULT '[]'::jsonb,
    version TEXT NOT NULL DEFAULT '',
    reserved_headroom_percent INTEGER NOT NULL DEFAULT 10,
    last_heartbeat_ms BIGINT NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS scale_vm_placements (
    workload_key TEXT PRIMARY KEY,
    vm_id TEXT NOT NULL,
    workload_kind TEXT NOT NULL,
    owner_id TEXT NOT NULL,
    environment TEXT NOT NULL,
    host_id TEXT NOT NULL,
    desired_state TEXT NOT NULL DEFAULT 'running',
    observed_state TEXT NOT NULL DEFAULT 'unknown',
    placement_generation BIGINT NOT NULL DEFAULT 1,
    lease_owner TEXT NOT NULL,
    lease_expiration_ms BIGINT NOT NULL,
    storage_reference TEXT NOT NULL,
    image_version TEXT NOT NULL,
    last_heartbeat_ms BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_scale_vm_placements_host
    ON scale_vm_placements (host_id, placement_generation);

CREATE TABLE IF NOT EXISTS scale_runs (
    run_id TEXT PRIMARY KEY,
    tenant_id TEXT NOT NULL,
    project_id TEXT NOT NULL,
    environment TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'pending',
    executor_owner TEXT,
    executor_generation BIGINT NOT NULL DEFAULT 0,
    idempotency_key TEXT NOT NULL,
    last_sequence BIGINT NOT NULL DEFAULT 0,
    outcome TEXT,
    updated_at_ms BIGINT NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS scale_run_events (
    event_id TEXT PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES scale_runs(run_id) ON DELETE CASCADE,
    sequence BIGINT NOT NULL,
    event_type TEXT NOT NULL,
    payload TEXT NOT NULL DEFAULT '',
    created_at_ms BIGINT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_scale_run_events_sequence
    ON scale_run_events (run_id, sequence);

CREATE TABLE IF NOT EXISTS scale_terminal_chunks (
    session_id TEXT NOT NULL,
    "offset" BIGINT NOT NULL,
    data TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL,
    PRIMARY KEY (session_id, "offset")
);

CREATE TABLE IF NOT EXISTS scale_machines (
    machine_id TEXT PRIMARY KEY,
    organization_id TEXT NOT NULL,
    name TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'enrolling',
    address TEXT NOT NULL,
    software_version TEXT NOT NULL,
    capabilities JSONB NOT NULL DEFAULT '[]'::jsonb,
    labels JSONB NOT NULL DEFAULT '[]'::jsonb,
    cpu_millicores INTEGER NOT NULL DEFAULT 0,
    memory_mb BIGINT NOT NULL DEFAULT 0,
    disk_mb BIGINT NOT NULL DEFAULT 0,
    enrollment_generation BIGINT NOT NULL DEFAULT 1,
    drain BOOLEAN NOT NULL DEFAULT FALSE,
    last_heartbeat_ms BIGINT NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS scale_assignments (
    machine_id TEXT NOT NULL REFERENCES scale_machines(machine_id) ON DELETE CASCADE,
    role TEXT NOT NULL,
    desired_replicas INTEGER NOT NULL DEFAULT 0,
    observed_replicas INTEGER NOT NULL DEFAULT 0,
    state TEXT NOT NULL DEFAULT 'enrolling',
    assignment_generation BIGINT NOT NULL DEFAULT 1,
    PRIMARY KEY (machine_id, role)
);

CREATE TABLE IF NOT EXISTS scale_audit_log (
    audit_id BIGSERIAL PRIMARY KEY,
    actor_id TEXT NOT NULL,
    tenant_id TEXT NOT NULL,
    action TEXT NOT NULL,
    machine_id TEXT NOT NULL,
    generation BIGINT NOT NULL,
    at_ms BIGINT NOT NULL,
    detail TEXT NOT NULL DEFAULT ''
);
