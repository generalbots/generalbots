-- Rollback: run 6.10.7-banking-consent/down.sql, which drops the indexes and
-- both consent tables. Existing connection rows are untouched (only the new
-- tables are removed), so prior integrations keep their credentials and
-- history; a rolling back deployment stops consulting banking_consents.

-- #4386 — read-only banking consent bound to the authorized workspace and
-- selected accounts. Credentials stay exclusively in ConnectionVault; these
-- tables hold only binding metadata, consent revisions and short-lived
-- authorization requests.

CREATE TABLE IF NOT EXISTS banking_consents (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    connection_id UUID NOT NULL UNIQUE REFERENCES integration_connections(id) ON DELETE CASCADE,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    owner_user_id UUID NOT NULL,
    provider_slug TEXT NOT NULL,
    environment TEXT NOT NULL DEFAULT 'sandbox',
    institution_id TEXT,
    institution_name TEXT,
    allowed_accounts JSONB NOT NULL DEFAULT '[]'::jsonb,
    granted_scopes JSONB NOT NULL DEFAULT '[]'::jsonb,
    expires_at TIMESTAMPTZ,
    consent_revision BIGINT NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'pending',
    revoked_at TIMESTAMPTZ,
    provider_revocation_pending BOOLEAN NOT NULL DEFAULT FALSE,
    provider_item_id TEXT,
    provider_connector_id TEXT,
    provider_consent_id TEXT,
    pending_approval BOOLEAN NOT NULL DEFAULT FALSE,
    last_verified_statement_start TEXT,
    last_verified_statement_end TEXT,
    last_verified_statement_currency TEXT,
    last_verified_statement_at TIMESTAMPTZ,
    last_statement_outcome TEXT,
    last_statement_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT banking_consents_status_check
        CHECK (status IN ('pending', 'active', 'revoked', 'expired'))
);

CREATE INDEX IF NOT EXISTS idx_banking_consents_scope
    ON banking_consents(org_id, branch_id, bot_id, owner_user_id);
CREATE INDEX IF NOT EXISTS idx_banking_consents_provider_status
    ON banking_consents(provider_slug, status);

CREATE TABLE IF NOT EXISTS banking_authorization_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    connection_id UUID REFERENCES integration_connections(id) ON DELETE SET NULL,
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    owner_user_id UUID NOT NULL,
    provider_slug TEXT NOT NULL,
    environment TEXT NOT NULL DEFAULT 'sandbox',
    institution_id TEXT,
    institution_name TEXT,
    session_id TEXT NOT NULL,
    requested_accounts JSONB NOT NULL DEFAULT '[]'::jsonb,
    requested_scopes JSONB NOT NULL DEFAULT '[]'::jsonb,
    available_accounts JSONB NOT NULL DEFAULT '[]'::jsonb,
    pkce_verifier TEXT NOT NULL,
    renew_only BOOLEAN NOT NULL DEFAULT FALSE,
    reconnect BOOLEAN NOT NULL DEFAULT FALSE,
    consent_expires_at TIMESTAMPTZ,
    base TEXT NOT NULL,
    return_to TEXT NOT NULL DEFAULT '/integrations',
    status TEXT NOT NULL DEFAULT 'pending',
    reason TEXT,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT banking_authorization_requests_status_check
        CHECK (status IN ('pending', 'processing', 'consumed', 'denied', 'failed', 'expired', 'cancelled'))
);

CREATE INDEX IF NOT EXISTS idx_banking_authorization_requests_scope
    ON banking_authorization_requests(org_id, branch_id, bot_id, owner_user_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_banking_authorization_requests_provider
    ON banking_authorization_requests(provider_slug, status, expires_at);
