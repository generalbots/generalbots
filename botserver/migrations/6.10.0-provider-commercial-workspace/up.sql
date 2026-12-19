-- #4238 / #4239 — seller-side commercial timeline, ownership isolation and
-- delegated provider workspace operations.

CREATE TABLE IF NOT EXISTS provider_workspace_settings (
    provider_org_id UUID PRIMARY KEY REFERENCES organizations(org_id) ON DELETE CASCADE,
    operating_branch_id UUID NOT NULL,
    timezone VARCHAR(64) NOT NULL DEFAULT 'UTC',
    default_currency VARCHAR(3) NOT NULL DEFAULT 'USD',
    lead_policy VARCHAR(32) NOT NULL DEFAULT 'activity',
    consent_required BOOLEAN NOT NULL DEFAULT true,
    pipeline_mapping JSONB NOT NULL DEFAULT '{}'::jsonb,
    settlement_configured BOOLEAN NOT NULL DEFAULT false,
    domain_verified BOOLEAN NOT NULL DEFAULT false,
    test_checkout_passed BOOLEAN NOT NULL DEFAULT false,
    first_offer_id UUID NULL,
    offer_share_slug VARCHAR(120) NULL,
    last_sync_at TIMESTAMPTZ NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT fk_provider_workspace_settings_branch
        FOREIGN KEY (provider_org_id, operating_branch_id)
        REFERENCES branches (org_id, id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS provider_workspace_grants (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    user_id UUID NULL,
    user_email VARCHAR(255) NOT NULL,
    role VARCHAR(40) NOT NULL,
    extra_scopes JSONB NOT NULL DEFAULT '[]'::jsonb,
    granted_by UUID NULL,
    granted_by_email VARCHAR(255) NULL,
    granted_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    revoked_at TIMESTAMPTZ NULL,
    revoked_by UUID NULL,
    revoked_by_email VARCHAR(255) NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (provider_org_id, user_email)
);

CREATE INDEX IF NOT EXISTS idx_provider_workspace_grants_actor
    ON provider_workspace_grants (provider_org_id, lower(user_email))
    WHERE revoked_at IS NULL;

CREATE TABLE IF NOT EXISTS provider_commercial_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    provider_branch_id UUID NULL,
    customer_relationship_id UUID NOT NULL,
    customer_org_id UUID NOT NULL,
    customer_branch_id UUID NULL,
    source_event_id VARCHAR(255) NOT NULL,
    source VARCHAR(64) NOT NULL,
    event_kind VARCHAR(64) NOT NULL,
    purchase_intent_key VARCHAR(255) NULL,
    stable_identity VARCHAR(255) NULL,
    customer_name VARCHAR(255) NOT NULL DEFAULT '',
    customer_email VARCHAR(255) NOT NULL DEFAULT '',
    quote_id UUID NULL,
    invoice_id UUID NULL,
    order_id UUID NULL,
    offer_revision VARCHAR(120) NULL,
    amount NUMERIC(14, 2) NULL,
    currency VARCHAR(3) NULL,
    requirements JSONB NOT NULL DEFAULT '[]'::jsonb,
    consent_email BOOLEAN NOT NULL DEFAULT false,
    consent_whatsapp BOOLEAN NOT NULL DEFAULT false,
    verified_email BOOLEAN NOT NULL DEFAULT false,
    responsible_owner_id UUID NULL,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    occurred_at TIMESTAMPTZ NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'pending',
    attempts INT NOT NULL DEFAULT 0,
    last_error TEXT NULL,
    processed_at TIMESTAMPTZ NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (provider_org_id, source_event_id),
    CONSTRAINT fk_provider_commercial_events_branch
        FOREIGN KEY (provider_org_id, provider_branch_id)
        REFERENCES branches (org_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_provider_commercial_events_customer
    ON provider_commercial_events (provider_org_id, customer_org_id, occurred_at DESC);

CREATE INDEX IF NOT EXISTS idx_provider_commercial_events_status
    ON provider_commercial_events (provider_org_id, status, occurred_at);

CREATE TABLE IF NOT EXISTS provider_commercial_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    provider_branch_id UUID NOT NULL,
    customer_org_id UUID NOT NULL,
    customer_branch_id UUID NULL,
    relationship_key VARCHAR(255) NOT NULL,
    link_kind VARCHAR(40) NOT NULL,
    entity_id UUID NULL,
    external_ref VARCHAR(255) NULL,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (provider_org_id, relationship_key, link_kind),
    CONSTRAINT fk_provider_commercial_links_branch
        FOREIGN KEY (provider_org_id, provider_branch_id)
        REFERENCES branches (org_id, id) ON DELETE RESTRICT
);

CREATE INDEX IF NOT EXISTS idx_provider_commercial_links_customer
    ON provider_commercial_links (provider_org_id, customer_org_id, link_kind);

CREATE TABLE IF NOT EXISTS provider_review_items (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    provider_branch_id UUID NULL,
    customer_org_id UUID NULL,
    event_id UUID NULL REFERENCES provider_commercial_events(id) ON DELETE SET NULL,
    kind VARCHAR(64) NOT NULL,
    summary TEXT NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'open',
    resolved_by UUID NULL,
    resolved_at TIMESTAMPTZ NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_provider_review_items_open
    ON provider_review_items (provider_org_id, customer_org_id, status);

CREATE TABLE IF NOT EXISTS provider_audit_log (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    actor_user_id UUID NULL,
    actor_email VARCHAR(255) NULL,
    action VARCHAR(100) NOT NULL,
    entity VARCHAR(64) NOT NULL,
    entity_id VARCHAR(255) NULL,
    reason TEXT NULL,
    details JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_provider_audit_provider_created
    ON provider_audit_log (provider_org_id, created_at DESC);

CREATE TABLE IF NOT EXISTS provider_offers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    provider_branch_id UUID NOT NULL,
    product_id UUID NULL,
    plan VARCHAR(120) NOT NULL,
    name VARCHAR(255) NOT NULL,
    description TEXT NULL,
    amount NUMERIC(14, 2) NOT NULL,
    currency VARCHAR(3) NOT NULL,
    billing_period VARCHAR(32) NOT NULL DEFAULT 'monthly',
    revision INT NOT NULL DEFAULT 1,
    is_active BOOLEAN NOT NULL DEFAULT true,
    requirements JSONB NOT NULL DEFAULT '[]'::jsonb,
    created_by UUID NULL,
    created_by_email VARCHAR(255) NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (provider_org_id, plan, revision),
    CONSTRAINT fk_provider_offers_branch
        FOREIGN KEY (provider_org_id, provider_branch_id)
        REFERENCES branches (org_id, id) ON DELETE RESTRICT
);
