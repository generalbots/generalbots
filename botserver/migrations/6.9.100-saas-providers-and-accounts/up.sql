-- SaaS provider registry and commercial account scope (#4224, #4225).
--
-- Additive only. Every existing organization, branch, invoice and subscription
-- keeps its identity; providers and customer accounts are explicitly linked
-- beside them. A provider is an explicit organization + commercial branch pair
-- in one installation, never inferred from row order, DNS, e-mail or display
-- name. The local installation row is seeded with a stable id so existing
-- deployments can be reconciled against one installation identity.

CREATE TABLE IF NOT EXISTS saas_installations (
    id UUID PRIMARY KEY,
    slug VARCHAR(120) NOT NULL UNIQUE,
    display_name VARCHAR(255) NOT NULL,
    is_local BOOLEAN NOT NULL DEFAULT FALSE,
    default_provider_id UUID,
    multi_seller_enabled BOOLEAN NOT NULL DEFAULT FALSE,
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_installations_one_local
    ON saas_installations ((is_local))
    WHERE is_local;

INSERT INTO saas_installations (id, slug, display_name, is_local)
VALUES ('00000000-0000-0000-0000-0000000000a1'::uuid, 'local', 'Local installation', TRUE)
ON CONFLICT DO NOTHING;

-- Composite keys enforce that a branch belongs to the named organization and
-- that a provider/account pair stays inside one installation.
CREATE UNIQUE INDEX IF NOT EXISTS uq_branches_org_id_id
    ON branches (org_id, id);

CREATE TABLE IF NOT EXISTS saas_providers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL REFERENCES saas_installations (id) ON DELETE CASCADE,
    operating_org_id UUID NOT NULL REFERENCES organizations (org_id) ON DELETE RESTRICT,
    commercial_branch_id UUID NOT NULL,
    slug VARCHAR(120) NOT NULL,
    display_name VARCHAR(255) NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'draft',
    revision BIGINT NOT NULL DEFAULT 1,
    settlement_status VARCHAR(32) NOT NULL DEFAULT 'unconfigured',
    offers_published BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_provider_status
        CHECK (status IN ('draft', 'active', 'paused', 'retired')),
    CONSTRAINT ck_saas_provider_settlement_status
        CHECK (settlement_status IN ('unconfigured', 'pending', 'configured', 'suspended')),
    CONSTRAINT ck_saas_provider_slug_normalized
        CHECK (slug = lower(slug) AND slug ~ '^[a-z0-9](?:[a-z0-9-]{0,118}[a-z0-9])?$'),
    CONSTRAINT fk_saas_provider_branch_membership
        FOREIGN KEY (operating_org_id, commercial_branch_id)
        REFERENCES branches (org_id, id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_providers_installation_id_id
    ON saas_providers (installation_id, id);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_providers_installation_slug
    ON saas_providers (installation_id, slug);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_providers_active_operating_org
    ON saas_providers (installation_id, operating_org_id)
    WHERE status = 'active';

CREATE INDEX IF NOT EXISTS idx_saas_providers_installation
    ON saas_providers (installation_id, status);

-- The default provider is an explicit single reference on the installation,
-- never inferred from row order. The composite FK keeps it in the same
-- installation and blocks deleting a provider that is still the default.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'fk_saas_installations_default_provider'
    ) THEN
        ALTER TABLE saas_installations
            ADD CONSTRAINT fk_saas_installations_default_provider
            FOREIGN KEY (id, default_provider_id)
            REFERENCES saas_providers (installation_id, id)
            ON DELETE RESTRICT;
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS saas_provider_domains (
    provider_id UUID NOT NULL REFERENCES saas_providers (id) ON DELETE CASCADE,
    normalized_host VARCHAR(255) NOT NULL,
    verified_at TIMESTAMPTZ,
    revoked_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (provider_id, normalized_host),
    CONSTRAINT ck_saas_provider_domain_normalized
        CHECK (
            normalized_host = lower(normalized_host)
            AND normalized_host NOT LIKE '%*%'
            AND normalized_host NOT LIKE '%.'
            AND normalized_host NOT LIKE '.%'
            AND normalized_host NOT LIKE '%..%'
        )
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_provider_domains_active_verified
    ON saas_provider_domains (normalized_host)
    WHERE verified_at IS NOT NULL AND revoked_at IS NULL;

CREATE INDEX IF NOT EXISTS idx_saas_provider_domains_provider
    ON saas_provider_domains (provider_id);

CREATE TABLE IF NOT EXISTS saas_provider_grants (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL,
    provider_id UUID NOT NULL,
    grantee_user_id UUID NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    role VARCHAR(32) NOT NULL DEFAULT 'operator',
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_provider_grant_role
        CHECK (role IN ('operator', 'admin')),
    CONSTRAINT ck_saas_provider_grant_status
        CHECK (status IN ('active', 'revoked')),
    CONSTRAINT fk_saas_provider_grant_provider
        FOREIGN KEY (installation_id, provider_id)
        REFERENCES saas_providers (installation_id, id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_provider_grants_active_grantee
    ON saas_provider_grants (provider_id, grantee_user_id)
    WHERE status = 'active';

CREATE TABLE IF NOT EXISTS saas_provider_offers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL,
    provider_id UUID NOT NULL,
    slug VARCHAR(120) NOT NULL,
    display_name VARCHAR(255) NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'draft',
    price_cents BIGINT NOT NULL DEFAULT 0,
    currency VARCHAR(3) NOT NULL DEFAULT 'USD',
    delivery_host VARCHAR(255),
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_provider_offer_status
        CHECK (status IN ('draft', 'published', 'archived')),
    CONSTRAINT ck_saas_provider_offer_price
        CHECK (price_cents >= 0),
    CONSTRAINT ck_saas_provider_offer_slug
        CHECK (slug = lower(slug) AND slug ~ '^[a-z0-9](?:[a-z0-9-]{0,118}[a-z0-9])?$'),
    CONSTRAINT fk_saas_provider_offer_provider
        FOREIGN KEY (installation_id, provider_id)
        REFERENCES saas_providers (installation_id, id) ON DELETE CASCADE
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_provider_offers_provider_slug
    ON saas_provider_offers (provider_id, slug);

CREATE TABLE IF NOT EXISTS saas_customer_accounts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL,
    provider_id UUID NOT NULL,
    customer_org_id UUID NOT NULL REFERENCES organizations (org_id) ON DELETE RESTRICT,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_customer_account_status
        CHECK (status IN ('active', 'suspended', 'closed')),
    CONSTRAINT fk_saas_customer_account_provider
        FOREIGN KEY (installation_id, provider_id)
        REFERENCES saas_providers (installation_id, id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_customer_accounts_provider_org
    ON saas_customer_accounts (installation_id, provider_id, customer_org_id)
    WHERE status = 'active';

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_customer_accounts_installation_id_id
    ON saas_customer_accounts (installation_id, id);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_customer_accounts_installation_provider_id
    ON saas_customer_accounts (installation_id, id, provider_id);

CREATE TABLE IF NOT EXISTS saas_customer_service_bindings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL,
    provider_id UUID NOT NULL,
    customer_account_id UUID NOT NULL,
    customer_org_id UUID NOT NULL,
    customer_branch_id UUID NOT NULL,
    service_scope VARCHAR(120) NOT NULL DEFAULT 'workspace',
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    revision BIGINT NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_customer_binding_status
        CHECK (status IN ('active', 'suspended', 'closed')),
    CONSTRAINT fk_saas_customer_binding_provider
        FOREIGN KEY (installation_id, provider_id)
        REFERENCES saas_providers (installation_id, id) ON DELETE RESTRICT,
    CONSTRAINT fk_saas_customer_binding_account_provider
        FOREIGN KEY (installation_id, customer_account_id, provider_id)
        REFERENCES saas_customer_accounts (installation_id, id, provider_id) ON DELETE RESTRICT,
    CONSTRAINT fk_saas_customer_binding_branch_membership
        FOREIGN KEY (customer_org_id, customer_branch_id)
        REFERENCES branches (org_id, id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_customer_bindings_active_scope
    ON saas_customer_service_bindings (installation_id, customer_branch_id, service_scope)
    WHERE status = 'active';

CREATE INDEX IF NOT EXISTS idx_saas_customer_bindings_account
    ON saas_customer_service_bindings (customer_account_id, status);

-- Typed side table carrying seller/account ownership for subscriptions, quotes,
-- invoices, payment mappings and XRM links without rewriting historic/legal
-- issuer columns on those records.
CREATE TABLE IF NOT EXISTS saas_commercial_record_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL,
    provider_id UUID NOT NULL,
    customer_account_id UUID NOT NULL,
    record_type VARCHAR(32) NOT NULL,
    record_id UUID NOT NULL,
    legal_issuer_org_id UUID REFERENCES organizations (org_id) ON DELETE RESTRICT,
    historic_owner_org_id UUID REFERENCES organizations (org_id) ON DELETE RESTRICT,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_commercial_record_type
        CHECK (record_type IN ('subscription', 'quote', 'invoice', 'payment_mapping', 'xrm_link')),
    CONSTRAINT ck_saas_commercial_record_status
        CHECK (status IN ('active', 'quarantined', 'archived')),
    CONSTRAINT fk_saas_commercial_record_account_provider
        FOREIGN KEY (installation_id, customer_account_id, provider_id)
        REFERENCES saas_customer_accounts (installation_id, id, provider_id) ON DELETE RESTRICT
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_saas_commercial_record_links_record
    ON saas_commercial_record_links (record_type, record_id);

CREATE INDEX IF NOT EXISTS idx_saas_commercial_record_links_scope
    ON saas_commercial_record_links (installation_id, provider_id, customer_account_id, status);

CREATE TABLE IF NOT EXISTS saas_legacy_owner_mappings (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL REFERENCES saas_installations (id) ON DELETE CASCADE,
    source_table VARCHAR(64) NOT NULL,
    source_id UUID NOT NULL,
    source_org_id UUID,
    source_branch_id UUID,
    approved_provider_id UUID NOT NULL,
    approved_customer_account_id UUID NOT NULL,
    approved_by UUID NOT NULL,
    reason TEXT NOT NULL,
    confidence VARCHAR(16) NOT NULL DEFAULT 'verified',
    status VARCHAR(16) NOT NULL DEFAULT 'approved',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_legacy_mapping_confidence
        CHECK (confidence IN ('verified', 'probable', 'ambiguous')),
    CONSTRAINT ck_saas_legacy_mapping_status
        CHECK (status IN ('approved', 'applied', 'rejected')),
    CONSTRAINT fk_saas_legacy_mapping_account_provider
        FOREIGN KEY (installation_id, approved_customer_account_id, approved_provider_id)
        REFERENCES saas_customer_accounts (installation_id, id, provider_id) ON DELETE RESTRICT,
    CONSTRAINT uq_saas_legacy_mapping_source
        UNIQUE (installation_id, source_table, source_id)
);

CREATE TABLE IF NOT EXISTS saas_reconciliation_runs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    installation_id UUID NOT NULL REFERENCES saas_installations (id) ON DELETE CASCADE,
    status VARCHAR(16) NOT NULL DEFAULT 'running',
    dry_run BOOLEAN NOT NULL DEFAULT TRUE,
    last_source_table VARCHAR(64),
    last_source_id UUID,
    checkpoint JSONB NOT NULL DEFAULT '{}'::jsonb,
    counts JSONB NOT NULL DEFAULT '{}'::jsonb,
    currency_totals JSONB NOT NULL DEFAULT '{}'::jsonb,
    started_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_reconciliation_status
        CHECK (status IN ('running', 'completed', 'failed', 'interrupted'))
);

CREATE TABLE IF NOT EXISTS saas_reconciliation_quarantine (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    run_id UUID NOT NULL REFERENCES saas_reconciliation_runs (id) ON DELETE CASCADE,
    installation_id UUID NOT NULL REFERENCES saas_installations (id) ON DELETE CASCADE,
    source_table VARCHAR(64) NOT NULL,
    source_id UUID NOT NULL,
    reason VARCHAR(64) NOT NULL,
    details JSONB NOT NULL DEFAULT '{}'::jsonb,
    status VARCHAR(16) NOT NULL DEFAULT 'open',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_saas_reconciliation_quarantine_status
        CHECK (status IN ('open', 'resolved', 'ignored')),
    CONSTRAINT uq_saas_reconciliation_quarantine_source
        UNIQUE (run_id, source_table, source_id)
);

CREATE INDEX IF NOT EXISTS idx_saas_reconciliation_quarantine_open
    ON saas_reconciliation_quarantine (installation_id, status, reason);
