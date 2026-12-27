-- #4244 — persisted, isolated Settings → Sample workday runs.
--
-- Each learner owns independent runs. Verified source packs are cached by
-- SHA-256 separately from the mutable working copies, participants and typed
-- application records. A run owns every child row; turning samples off never
-- scans or deletes unrelated data.

CREATE TABLE IF NOT EXISTS sample_workday_pack_cache (
    sha256 TEXT PRIMARY KEY,
    template_id TEXT NOT NULL,
    locale TEXT NOT NULL,
    bytes BYTEA NOT NULL,
    size BIGINT NOT NULL,
    catalog_version INTEGER NOT NULL DEFAULT 1,
    catalog_sha256 TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_sample_workday_pack_cache_template_locale
    ON sample_workday_pack_cache (template_id, locale, updated_at DESC);

CREATE TABLE IF NOT EXISTS sample_workday_runs (
    id UUID PRIMARY KEY,
    owner_user_id UUID NOT NULL,
    source_org_id UUID,
    source_branch_id UUID,
    template_id TEXT NOT NULL,
    locale TEXT NOT NULL,
    reference_date TEXT NOT NULL,
    time_zone TEXT NOT NULL DEFAULT 'UTC',
    status TEXT NOT NULL,
    revision BIGINT NOT NULL DEFAULT 0,
    enabled_groups JSONB NOT NULL DEFAULT '[]'::jsonb,
    catalog_version INTEGER NOT NULL DEFAULT 1,
    catalog_sha256 TEXT,
    pack_sha256 TEXT,
    pack_bytes BIGINT,
    pack_source TEXT,
    drive_mirror_status TEXT NOT NULL DEFAULT 'pending',
    drive_prefix TEXT,
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    activated_at TIMESTAMPTZ,
    suspended_at TIMESTAMPTZ
);
CREATE INDEX IF NOT EXISTS idx_sample_workday_runs_owner
    ON sample_workday_runs (owner_user_id, updated_at DESC);
CREATE UNIQUE INDEX IF NOT EXISTS uq_sample_workday_runs_active_owner
    ON sample_workday_runs (owner_user_id) WHERE status = 'active';

CREATE TABLE IF NOT EXISTS sample_workday_participants (
    id UUID PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES sample_workday_runs(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    role TEXT NOT NULL,
    alias TEXT NOT NULL,
    email TEXT NOT NULL,
    display_name TEXT NOT NULL,
    job_title TEXT NOT NULL,
    password_hash TEXT NOT NULL,
    credential_version INTEGER NOT NULL DEFAULT 1,
    credential_issued_at TIMESTAMPTZ,
    credential_expires_at TIMESTAMPTZ,
    credential_revealed_at TIMESTAMPTZ,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (run_id, role),
    UNIQUE (run_id, user_id),
    UNIQUE (email),
    UNIQUE (user_id)
);
CREATE INDEX IF NOT EXISTS idx_sample_workday_participants_run
    ON sample_workday_participants (run_id);

CREATE TABLE IF NOT EXISTS sample_workday_sessions (
    token_hash TEXT PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES sample_workday_runs(id) ON DELETE CASCADE,
    participant_id UUID NOT NULL REFERENCES sample_workday_participants(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_sample_workday_sessions_participant
    ON sample_workday_sessions (participant_id);

CREATE TABLE IF NOT EXISTS sample_workday_originals (
    run_id UUID NOT NULL REFERENCES sample_workday_runs(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    filename TEXT NOT NULL,
    sha256 TEXT NOT NULL,
    bytes BYTEA NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (run_id, kind)
);

CREATE TABLE IF NOT EXISTS sample_workday_drive_objects (
    id UUID PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES sample_workday_runs(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    folder TEXT NOT NULL,
    filename TEXT NOT NULL,
    group_id TEXT NOT NULL,
    mime_type TEXT NOT NULL,
    size BIGINT NOT NULL,
    sha256 TEXT NOT NULL,
    original_sha256 TEXT,
    version INTEGER NOT NULL DEFAULT 1,
    content BYTEA NOT NULL,
    drive_bucket TEXT,
    drive_key TEXT,
    drive_mirrored BOOLEAN NOT NULL DEFAULT FALSE,
    updated_by_user_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (run_id, path)
);
CREATE INDEX IF NOT EXISTS idx_sample_workday_drive_objects_run
    ON sample_workday_drive_objects (run_id, folder);

CREATE TABLE IF NOT EXISTS sample_workday_records (
    id UUID PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES sample_workday_runs(id) ON DELETE CASCADE,
    app_id TEXT NOT NULL,
    group_id TEXT NOT NULL,
    record_key TEXT NOT NULL,
    record_type TEXT NOT NULL,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    owner_participant_id UUID,
    version INTEGER NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (run_id, app_id, record_key)
);
CREATE INDEX IF NOT EXISTS idx_sample_workday_records_run_group
    ON sample_workday_records (run_id, group_id, app_id);

CREATE TABLE IF NOT EXISTS sample_workday_events (
    id BIGSERIAL PRIMARY KEY,
    run_id UUID NOT NULL REFERENCES sample_workday_runs(id) ON DELETE CASCADE,
    revision BIGINT NOT NULL,
    kind TEXT NOT NULL,
    app_ids JSONB NOT NULL DEFAULT '[]'::jsonb,
    actor_user_id UUID,
    actor_participant_id UUID,
    idempotency_key TEXT,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_sample_workday_events_run
    ON sample_workday_events (run_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS uq_sample_workday_events_idempotency
    ON sample_workday_events (run_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
