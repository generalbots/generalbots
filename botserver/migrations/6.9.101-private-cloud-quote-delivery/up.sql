-- Private Cloud delivery separation (#4236).
--
-- Quote requests are trackable inquiries with an owner, reference and status;
-- creating one never creates a processor session, invoice, subscription or
-- compute resource. Deployments are durable configuration/job records with
-- explicit buying mode, deployment mode, ownership, operator, data location and
-- billing start.

CREATE TABLE IF NOT EXISTS private_cloud_quote_requests (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    provider VARCHAR(120) NOT NULL,
    seller VARCHAR(120) NOT NULL,
    reference VARCHAR(64) NOT NULL UNIQUE,
    owner VARCHAR(255) NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'submitted',
    purchase_mode VARCHAR(32) NOT NULL DEFAULT 'request_quote',
    deployment_mode VARCHAR(32) NOT NULL,
    offer_id VARCHAR(120) NOT NULL,
    contact_name VARCHAR(255) NOT NULL,
    contact_email VARCHAR(255) NOT NULL,
    company VARCHAR(255),
    region VARCHAR(120) NOT NULL,
    capacity VARCHAR(120),
    data_residency VARCHAR(120),
    network_requirements TEXT,
    notes TEXT,
    contact_consent BOOLEAN NOT NULL DEFAULT FALSE,
    idempotency_key VARCHAR(128),
    billing_quote_id UUID REFERENCES billing_quotes (id) ON DELETE SET NULL,
    xrm_contact_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_pc_quote_status
        CHECK (status IN ('submitted', 'in_review', 'quoted', 'closed', 'withdrawn')),
    CONSTRAINT ck_pc_quote_purchase_mode
        CHECK (purchase_mode = 'request_quote'),
    CONSTRAINT ck_pc_quote_deployment_mode
        CHECK (deployment_mode IN ('provider_managed', 'customer_managed')),
    CONSTRAINT ck_pc_quote_consent
        CHECK (contact_consent = TRUE)
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_pc_quote_branch_idempotency
    ON private_cloud_quote_requests (branch_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL AND idempotency_key <> '';

CREATE INDEX IF NOT EXISTS idx_pc_quote_org_provider
    ON private_cloud_quote_requests (org_id, provider, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_pc_quote_branch
    ON private_cloud_quote_requests (branch_id, created_at DESC);

CREATE TABLE IF NOT EXISTS private_cloud_deployments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    workspace_id UUID,
    quote_request_id UUID REFERENCES private_cloud_quote_requests (id) ON DELETE SET NULL,
    provider VARCHAR(120) NOT NULL,
    seller VARCHAR(120) NOT NULL,
    offer_id VARCHAR(120) NOT NULL,
    purchase_mode VARCHAR(32) NOT NULL DEFAULT 'fixed_order',
    deployment_mode VARCHAR(32) NOT NULL,
    ownership VARCHAR(32) NOT NULL,
    operator VARCHAR(255) NOT NULL,
    data_location VARCHAR(120) NOT NULL,
    billing_start VARCHAR(64) NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'requested',
    sku VARCHAR(120) NOT NULL,
    region VARCHAR(120) NOT NULL,
    cost_cents BIGINT,
    currency VARCHAR(3) NOT NULL DEFAULT 'USD',
    approved_by UUID,
    approved_at TIMESTAMPTZ,
    external_resource_id VARCHAR(255),
    infrastructure_ready BOOLEAN NOT NULL DEFAULT FALSE,
    workspace_ready BOOLEAN NOT NULL DEFAULT FALSE,
    validated_at TIMESTAMPTZ,
    support_trail JSONB NOT NULL DEFAULT '[]'::jsonb,
    config JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_pc_deployment_purchase_mode
        CHECK (purchase_mode IN ('request_quote', 'fixed_order')),
    CONSTRAINT ck_pc_deployment_mode
        CHECK (deployment_mode IN ('provider_managed', 'customer_managed')),
    CONSTRAINT ck_pc_deployment_status
        CHECK (status IN ('requested', 'approved', 'provisioning', 'validating',
                          'ready', 'needs_attention', 'cleaned_up')),
    CONSTRAINT ck_pc_deployment_ownership
        CHECK (ownership IN ('provider_dedicated', 'customer_infrastructure')),
    CONSTRAINT ck_pc_deployment_billing_start
        CHECK (billing_start IN ('on_approval', 'on_infrastructure_ready', 'on_workspace_ready'))
);

CREATE INDEX IF NOT EXISTS idx_pc_deployments_org_branch
    ON private_cloud_deployments (org_id, branch_id, created_at DESC);

CREATE INDEX IF NOT EXISTS idx_pc_deployments_quote
    ON private_cloud_deployments (quote_request_id);
