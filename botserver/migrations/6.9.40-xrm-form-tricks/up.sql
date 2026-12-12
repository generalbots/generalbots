-- #3330 / #3331 — deterministic form scan, learnable form tricks, human
-- handoff in the Browser app, the XRM task queue and versioned prompts.
-- Every row is tenant-scoped by `org_id`/`branch_id`; nothing here stores a
-- credential, a secret value or a production record.

-- ---------------------------------------------------------------------------
-- 1. Learned mappings (form tricks)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_form_tricks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    vendor VARCHAR(60) NOT NULL DEFAULT 'native',
    url_pattern TEXT NOT NULL DEFAULT '',
    page_fingerprint VARCHAR(64) NOT NULL DEFAULT '',
    field_selector TEXT NOT NULL,
    field_label TEXT,
    canonical_key VARCHAR(120),
    action VARCHAR(20) NOT NULL DEFAULT 'fill',
    value_template TEXT,
    confidence NUMERIC(5,4) NOT NULL DEFAULT 0.5000,
    successes INT NOT NULL DEFAULT 0,
    failures INT NOT NULL DEFAULT 0,
    last_used_at TIMESTAMPTZ,
    source VARCHAR(20) NOT NULL DEFAULT 'llm',
    notes TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS xrm_form_tricks_scope_field
    ON xrm_form_tricks (branch_id, vendor, page_fingerprint, field_selector);
CREATE INDEX IF NOT EXISTS xrm_form_tricks_vendor
    ON xrm_form_tricks (org_id, branch_id, vendor);
CREATE INDEX IF NOT EXISTS xrm_form_tricks_pattern
    ON xrm_form_tricks (org_id, branch_id, url_pattern);

-- ---------------------------------------------------------------------------
-- 2. One fill attempt (deterministic scan + map + handoff)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_form_fill_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    task_id UUID,
    programme_form_id UUID,
    browser_session_id TEXT,
    url TEXT NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'ready',
    handoff_reason TEXT,
    field_map JSONB NOT NULL DEFAULT '{}'::jsonb,
    missing_facts JSONB NOT NULL DEFAULT '[]'::jsonb,
    evidence JSONB NOT NULL DEFAULT '{}'::jsonb,
    screenshot BYTEA,
    screenshot_url TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS xrm_form_fill_runs_scope
    ON xrm_form_fill_runs (org_id, branch_id, created_at DESC);
CREATE INDEX IF NOT EXISTS xrm_form_fill_runs_task
    ON xrm_form_fill_runs (task_id);

-- ---------------------------------------------------------------------------
-- 3. The XRM task queue ("Needs you" is human_review/form tasks)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_tasks (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    task_key TEXT NOT NULL,
    task_type VARCHAR(20) NOT NULL DEFAULT 'human_review',
    title TEXT NOT NULL,
    lane VARCHAR(60),
    priority INT NOT NULL DEFAULT 0,
    status VARCHAR(20) NOT NULL DEFAULT 'open',
    owner_id UUID,
    blocker TEXT,
    reason TEXT,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    evidence JSONB NOT NULL DEFAULT '{}'::jsonb,
    form_id UUID,
    browser_session_id TEXT,
    due_at TIMESTAMPTZ,
    scheduled_for TIMESTAMPTZ,
    last_run_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS xrm_tasks_scope_key
    ON xrm_tasks (org_id, branch_id, task_key);
CREATE INDEX IF NOT EXISTS xrm_tasks_queue
    ON xrm_tasks (org_id, branch_id, task_type, status, priority DESC);

-- ---------------------------------------------------------------------------
-- 4. Discovered programme forms (hunt output)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_programme_forms (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    name TEXT NOT NULL,
    funder TEXT,
    url TEXT NOT NULL,
    lane VARCHAR(60),
    form_vendor VARCHAR(60),
    criteria JSONB NOT NULL DEFAULT '{}'::jsonb,
    status VARCHAR(40) NOT NULL DEFAULT 'discovered',
    contact_id UUID,
    discovered_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb
);

CREATE UNIQUE INDEX IF NOT EXISTS xrm_programme_forms_scope_url
    ON xrm_programme_forms (org_id, branch_id, url);

-- ---------------------------------------------------------------------------
-- 5. Profile facts and vendor-specific field data
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_profile_fields (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    canonical_key VARCHAR(120) NOT NULL,
    label TEXT,
    value TEXT,
    sensitive BOOLEAN NOT NULL DEFAULT false,
    source VARCHAR(40),
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS xrm_profile_fields_scope_key
    ON xrm_profile_fields (org_id, branch_id, canonical_key);

CREATE TABLE IF NOT EXISTS xrm_profile_form_data (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    vendor VARCHAR(60) NOT NULL DEFAULT 'native',
    field_selector TEXT NOT NULL,
    canonical_key VARCHAR(120),
    value_template TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS xrm_profile_form_data_scope
    ON xrm_profile_form_data (org_id, branch_id, vendor);

-- ---------------------------------------------------------------------------
-- 6. Versioned prompts (never hard-coded in Rust)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_prompts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    slug VARCHAR(80) NOT NULL,
    version INT NOT NULL DEFAULT 1,
    body TEXT NOT NULL,
    is_active BOOLEAN NOT NULL DEFAULT false,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS xrm_prompts_slug_version
    ON xrm_prompts (slug, version);
CREATE UNIQUE INDEX IF NOT EXISTS xrm_prompts_one_active
    ON xrm_prompts (slug) WHERE is_active;

INSERT INTO xrm_prompts (slug, version, body, is_active, metadata) VALUES
    ('system', 1, 'You are the XRM operations assistant. Use only recorded facts and never invent a value.', true, '{"synthetic":true}'::jsonb),
    ('form', 1, 'Map each visible form field to a canonical profile key. Return selector, key and action only; never return a value.', true, '{"synthetic":true}'::jsonb),
    ('hunt', 1, 'Classify the page and extract only publicly published contact details. Propose a lane and one follow-up task.', true, '{"synthetic":true}'::jsonb)
ON CONFLICT (slug, version) DO NOTHING;
