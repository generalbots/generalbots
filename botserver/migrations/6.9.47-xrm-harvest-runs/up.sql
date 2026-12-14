-- #3344 — durable harvest runs. Every confirmed hunt apply records the exact
-- proposal that was reviewed, the public contacts it wrote and the form/task
-- it produced, so a later reader can verify the run without trusting the
-- browser response. Tenant-scoped like every other XRM table.

CREATE TABLE IF NOT EXISTS xrm_harvest_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    url TEXT NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'applied',
    lane VARCHAR(60),
    fingerprint VARCHAR(64) NOT NULL DEFAULT '',
    proposal JSONB NOT NULL DEFAULT '{}'::jsonb,
    evidence JSONB NOT NULL DEFAULT '{}'::jsonb,
    programme_form_id UUID,
    contact_id UUID,
    task_id UUID,
    actor TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS xrm_harvest_runs_scope
    ON xrm_harvest_runs (org_id, branch_id, created_at DESC);
CREATE INDEX IF NOT EXISTS xrm_harvest_runs_fingerprint
    ON xrm_harvest_runs (org_id, branch_id, fingerprint);
