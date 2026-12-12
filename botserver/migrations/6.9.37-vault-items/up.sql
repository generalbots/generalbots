-- #3321 — first-class Vault credentials app. Secret values live only in
-- HashiCorp Vault KV (`gbo/credentials/<item_id>`); this schema stores the
-- queryable metadata plus the audit trail and short-lived step-up grants.

CREATE TABLE IF NOT EXISTS vault_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NULL,
    owner_user_id UUID NOT NULL,
    name VARCHAR(200) NOT NULL,
    category VARCHAR(40) NOT NULL DEFAULT 'app',
    environment VARCHAR(20) NOT NULL DEFAULT 'prod',
    username VARCHAR(200) NULL,
    url VARCHAR(700) NULL,
    notes TEXT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'active',
    expires_at TIMESTAMPTZ NULL,
    last_rotated_at TIMESTAMPTZ NULL,
    credential_version BIGINT NOT NULL DEFAULT 1,
    tags TEXT[] NULL,
    metadata JSONB NOT NULL DEFAULT '{}',
    vault_path VARCHAR(700) NOT NULL UNIQUE,
    secret_present BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS vault_items_scope_idx
    ON vault_items (org_id, branch_id, owner_user_id);
CREATE INDEX IF NOT EXISTS vault_items_status_idx
    ON vault_items (org_id, status);

CREATE TABLE IF NOT EXISTS vault_item_shares (
    item_id UUID NOT NULL REFERENCES vault_items(id) ON DELETE CASCADE,
    user_id UUID NOT NULL,
    role VARCHAR(20) NOT NULL DEFAULT 'viewer',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (item_id, user_id)
);

CREATE TABLE IF NOT EXISTS vault_item_events (
    id BIGSERIAL PRIMARY KEY,
    item_id UUID NULL,
    org_id UUID NOT NULL,
    actor_user_id UUID NULL,
    actor_email TEXT NULL,
    action VARCHAR(40) NOT NULL,
    allowed BOOLEAN NOT NULL,
    reason VARCHAR(120) NULL,
    ip TEXT NULL,
    metadata JSONB NOT NULL DEFAULT '{}',
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS vault_item_events_org_idx
    ON vault_item_events (org_id, created_at DESC);

CREATE TABLE IF NOT EXISTS vault_stepups (
    token_sha256 TEXT PRIMARY KEY,
    user_id UUID NOT NULL,
    org_id UUID NOT NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS vault_stepups_expiry_idx
    ON vault_stepups (expires_at);
