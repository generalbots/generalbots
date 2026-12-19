-- #4232 — durable idempotent bot creation inside an existing Cloud workspace.
-- A creation row is the reservation/ledger for one requested bot: the stable
-- creation ID is the primary key, the fingerprint prevents replaying the ID for
-- a different request, and reserved_slot keeps a quota slot while provisioning
-- or cleanup is still in flight.
CREATE TABLE IF NOT EXISTS cloud_bot_provisions (
    id UUID PRIMARY KEY,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    subscription_id UUID,
    requested_by UUID,
    bot_id UUID NOT NULL,
    bot_name VARCHAR(255) NOT NULL,
    bot_slug VARCHAR(255) NOT NULL,
    workspace_id UUID,
    template VARCHAR(255),
    fingerprint VARCHAR(64) NOT NULL,
    status VARCHAR(24) NOT NULL DEFAULT 'pending',
    error_code VARCHAR(64),
    reserved_slot BOOLEAN NOT NULL DEFAULT TRUE,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_attempt_at TIMESTAMPTZ,
    ready_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_cloud_bot_provisions_org_status
    ON cloud_bot_provisions (org_id, status, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_cloud_bot_provisions_subscription_status
    ON cloud_bot_provisions (subscription_id, status)
    WHERE reserved_slot = TRUE;

CREATE UNIQUE INDEX IF NOT EXISTS idx_cloud_bot_provisions_branch_slug_live
    ON cloud_bot_provisions (branch_id, bot_slug)
    WHERE status IN ('pending', 'ready');
