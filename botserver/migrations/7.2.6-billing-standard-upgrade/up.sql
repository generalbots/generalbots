-- #4235 — durable Standard upgrade quotes, activation evidence and idempotency
-- receipts. Quotes are immutable server-priced snapshots bound to one account
-- branch, seller branch and published offer revision. Activation evidence is
-- recorded separately so a paid upgrade needs a processor settlement and a
-- trial upgrade needs a recorded trial voucher.
CREATE TABLE IF NOT EXISTS billing_subscription_quotes (
    id UUID PRIMARY KEY,
    quote_revision INTEGER NOT NULL DEFAULT 1 CHECK (quote_revision > 0),
    customer_account_branch_id UUID NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    customer_account_org_id UUID NOT NULL,
    seller_branch_id UUID NOT NULL REFERENCES branches(id) ON DELETE RESTRICT,
    offer_id UUID NOT NULL,
    offer_revision BIGINT NOT NULL CHECK (offer_revision > 0),
    offer_code VARCHAR(255) NOT NULL,
    sku VARCHAR(255) NOT NULL,
    entitlement_plan VARCHAR(64) NOT NULL,
    period VARCHAR(16) NOT NULL CHECK (period IN ('monthly', 'yearly', 'one_time')),
    quantity BIGINT NOT NULL DEFAULT 1 CHECK (quantity > 0),
    currency VARCHAR(3) NOT NULL,
    unit_amount_minor BIGINT NOT NULL CHECK (unit_amount_minor >= 0),
    subtotal_minor BIGINT NOT NULL CHECK (subtotal_minor >= 0),
    discount_minor BIGINT NOT NULL DEFAULT 0 CHECK (discount_minor >= 0),
    tax_minor BIGINT NOT NULL DEFAULT 0 CHECK (tax_minor >= 0),
    total_minor BIGINT NOT NULL CHECK (total_minor >= 0),
    due_now_minor BIGINT NOT NULL CHECK (due_now_minor >= 0),
    recurring_amount_minor BIGINT NOT NULL CHECK (recurring_amount_minor >= 0),
    trial_days INTEGER NOT NULL DEFAULT 0 CHECK (trial_days >= 0),
    terms_version VARCHAR(64) NOT NULL,
    status VARCHAR(32) NOT NULL DEFAULT 'review'
        CHECK (status IN ('draft', 'review', 'accepted', 'consumed', 'expired', 'superseded')),
    issued_at TIMESTAMPTZ NOT NULL,
    valid_until TIMESTAMPTZ NOT NULL,
    accepted_at TIMESTAMPTZ,
    idempotency_key TEXT,
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ck_subscription_quote_validity CHECK (valid_until > issued_at),
    CONSTRAINT ck_subscription_quote_total CHECK (total_minor = subtotal_minor - discount_minor + tax_minor),
    CONSTRAINT ck_subscription_quote_due CHECK (due_now_minor <= total_minor)
);

CREATE INDEX IF NOT EXISTS idx_billing_subscription_quotes_account
    ON billing_subscription_quotes (customer_account_branch_id, issued_at DESC);
CREATE INDEX IF NOT EXISTS idx_billing_subscription_quotes_offer
    ON billing_subscription_quotes (seller_branch_id, offer_id, offer_revision);

CREATE TABLE IF NOT EXISTS billing_subscription_quote_evidence (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    quote_id UUID NOT NULL REFERENCES billing_subscription_quotes(id) ON DELETE CASCADE,
    branch_id UUID NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    kind VARCHAR(32) NOT NULL
        CHECK (kind IN ('trial_voucher', 'settlement_confirmed', 'settlement_declined')),
    reference VARCHAR(255) NOT NULL,
    amount_minor BIGINT NOT NULL DEFAULT 0 CHECK (amount_minor >= 0),
    currency VARCHAR(3),
    trial_days INTEGER CHECK (trial_days IS NULL OR (trial_days > 0 AND trial_days <= 180)),
    recorded_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    payload JSONB NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(payload) = 'object'),
    CONSTRAINT uq_subscription_quote_evidence UNIQUE (quote_id, kind, reference)
);

CREATE INDEX IF NOT EXISTS idx_billing_subscription_quote_evidence_lookup
    ON billing_subscription_quote_evidence (quote_id, branch_id, kind, recorded_at DESC);

CREATE TABLE IF NOT EXISTS billing_subscription_upgrade_receipts (
    branch_id UUID NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    idempotency_key VARCHAR(255) NOT NULL CHECK (length(btrim(idempotency_key)) > 0),
    subscription_id UUID NOT NULL,
    quote_id UUID REFERENCES billing_subscription_quotes(id) ON DELETE SET NULL,
    outcome VARCHAR(32) NOT NULL CHECK (outcome IN ('applied', 'already_standard')),
    response JSONB NOT NULL CHECK (jsonb_typeof(response) = 'object'),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (branch_id, idempotency_key)
);

CREATE INDEX IF NOT EXISTS idx_billing_subscription_upgrade_receipts_subscription
    ON billing_subscription_upgrade_receipts (subscription_id);
