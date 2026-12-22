-- #4591 — Cloud login identity providers (Google / Microsoft).
--
-- Metadata only: the OAuth client secret lives exclusively in Vault under
-- `secret/gbo/cloud/auth-providers/<provider>`. No secret column exists here.
-- The fixed provider catalog is seeded disabled so admin list/get always has
-- an explicit row to configure and version-check.

CREATE TABLE IF NOT EXISTS cloud_auth_providers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider VARCHAR(32) NOT NULL UNIQUE,
    enabled BOOLEAN NOT NULL DEFAULT FALSE,
    client_id VARCHAR(255) NOT NULL DEFAULT '',
    microsoft_tenant VARCHAR(128) NULL,
    allowed_email_domains JSONB NOT NULL DEFAULT '[]'::jsonb,
    redirect_uri VARCHAR(700) NOT NULL DEFAULT '',
    version BIGINT NOT NULL DEFAULT 1,
    secret_version BIGINT NOT NULL DEFAULT 0,
    updated_by VARCHAR(320) NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_cloud_auth_providers_provider
        CHECK (provider IN ('google', 'microsoft')),
    CONSTRAINT ck_cloud_auth_providers_domains_array
        CHECK (jsonb_typeof(allowed_email_domains) = 'array'),
    CONSTRAINT ck_cloud_auth_providers_version
        CHECK (version >= 1 AND secret_version >= 0)
);

INSERT INTO cloud_auth_providers
    (id, provider, enabled, client_id, microsoft_tenant, allowed_email_domains,
     redirect_uri, version, secret_version, created_at, updated_at)
VALUES
    (gen_random_uuid(), 'google', FALSE, '', NULL, '[]'::jsonb, '', 1, 0, NOW(), NOW()),
    (gen_random_uuid(), 'microsoft', FALSE, '', 'common', '[]'::jsonb, '', 1, 0, NOW(), NOW())
ON CONFLICT (provider) DO NOTHING;
