-- #4638 — durable, cross-replica device pairing requests and paired-device grants.
--
-- Only SHA-256 hashes of one-time pairing codes and issued session tokens are
-- stored here. Raw codes, QR payloads, JWTs and provider credentials never
-- enter these tables. Expired requests are pruned by the application and the
-- partial unique index keeps one pending request per user and purpose.

CREATE TABLE IF NOT EXISTS auth_device_pairings (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL,
    purpose VARCHAR(16) NOT NULL,
    code_hash VARCHAR(64) NOT NULL UNIQUE,
    status VARCHAR(16) NOT NULL DEFAULT 'pending',
    expires_at TIMESTAMPTZ NOT NULL,
    device_label VARCHAR(120) NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    approved_at TIMESTAMPTZ NULL,
    denied_at TIMESTAMPTZ NULL,
    consumed_at TIMESTAMPTZ NULL,
    CONSTRAINT ck_auth_device_pairings_purpose
        CHECK (purpose IN ('login', 'free-ai')),
    CONSTRAINT ck_auth_device_pairings_status
        CHECK (status IN ('pending', 'consumed', 'denied', 'cancelled', 'expired')),
    CONSTRAINT ck_auth_device_pairings_attempts
        CHECK (attempts >= 0 AND attempts <= 20)
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_auth_device_pairings_active
    ON auth_device_pairings (user_id, purpose)
    WHERE status = 'pending';

CREATE INDEX IF NOT EXISTS idx_auth_device_pairings_expires
    ON auth_device_pairings (expires_at);

CREATE TABLE IF NOT EXISTS auth_device_grants (
    id UUID PRIMARY KEY,
    user_id UUID NOT NULL,
    pairing_id UUID NULL REFERENCES auth_device_pairings(id) ON DELETE SET NULL,
    purpose VARCHAR(16) NOT NULL,
    device_label VARCHAR(120) NULL,
    token_hash VARCHAR(64) NOT NULL UNIQUE,
    scopes JSONB NOT NULL DEFAULT '["free-router"]'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at TIMESTAMPTZ NULL,
    revoked_at TIMESTAMPTZ NULL,
    expires_at TIMESTAMPTZ NULL,
    CONSTRAINT ck_auth_device_grants_purpose
        CHECK (purpose IN ('login', 'free-ai'))
);

CREATE INDEX IF NOT EXISTS idx_auth_device_grants_user
    ON auth_device_grants (user_id, created_at DESC);
