-- #3071 — a deal document lives in Drive; this table only records which
-- object belongs to which deal, so both collaborators in a branch can list
-- and open it without transferring ownership.
CREATE TABLE IF NOT EXISTS xrm_attachments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    opportunity_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    name TEXT NOT NULL,
    bucket TEXT NOT NULL DEFAULT '',
    object_key TEXT NOT NULL,
    mime TEXT NOT NULL DEFAULT 'application/octet-stream',
    size BIGINT NOT NULL DEFAULT 0,
    uploaded_by TEXT NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_xrm_attachments_deal
    ON xrm_attachments (opportunity_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_xrm_attachments_branch
    ON xrm_attachments (branch_id);
