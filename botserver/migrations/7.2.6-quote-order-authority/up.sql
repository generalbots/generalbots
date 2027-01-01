-- #4233 — durable quote revisions and order intents. Server-priced quote
-- snapshots and accepted orders are the checkout authority across restarts;
-- a quote revision is immutable once accepted/consumed, and an idempotency
-- key maps to exactly one order.

CREATE TABLE IF NOT EXISTS cloud_quote_revisions (
    quote_id UUID NOT NULL,
    quote_revision INTEGER NOT NULL CHECK (quote_revision > 0),
    customer_account_branch_id UUID NOT NULL,
    customer_account_org_id UUID NOT NULL,
    seller_branch_id UUID NOT NULL,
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
    PRIMARY KEY (quote_id, quote_revision),
    CONSTRAINT ck_cloud_quote_validity CHECK (valid_until > issued_at),
    CONSTRAINT ck_cloud_quote_total CHECK (total_minor = subtotal_minor - discount_minor + tax_minor),
    CONSTRAINT ck_cloud_quote_due CHECK (due_now_minor <= total_minor)
);

CREATE INDEX IF NOT EXISTS idx_cloud_quote_revisions_account
    ON cloud_quote_revisions (customer_account_branch_id, issued_at DESC);
CREATE INDEX IF NOT EXISTS idx_cloud_quote_revisions_offer
    ON cloud_quote_revisions (seller_branch_id, offer_id, offer_revision);
CREATE INDEX IF NOT EXISTS idx_cloud_quote_revisions_idempotency
    ON cloud_quote_revisions (idempotency_key)
    WHERE idempotency_key IS NOT NULL;

CREATE TABLE IF NOT EXISTS cloud_orders (
    order_id UUID PRIMARY KEY,
    idempotency_key TEXT NOT NULL UNIQUE CHECK (length(btrim(idempotency_key)) > 0),
    quote_id UUID NOT NULL,
    quote_revision INTEGER NOT NULL CHECK (quote_revision > 0),
    customer_account_branch_id UUID NOT NULL,
    customer_account_org_id UUID NOT NULL,
    seller_branch_id UUID NOT NULL,
    offer_id UUID NOT NULL,
    offer_revision BIGINT NOT NULL CHECK (offer_revision > 0),
    currency VARCHAR(3) NOT NULL,
    total_minor BIGINT NOT NULL CHECK (total_minor >= 0),
    due_now_minor BIGINT NOT NULL CHECK (due_now_minor >= 0),
    transition VARCHAR(32) NOT NULL
        CHECK (transition IN ('paid_checkout', 'trial_start', 'free_activation', 'custom_quote')),
    status VARCHAR(32) NOT NULL DEFAULT 'draft'
        CHECK (status IN ('draft', 'awaiting_payment', 'invoice_issued', 'paid', 'cancelled')),
    invoice_id UUID,
    processor_session_id TEXT,
    settlement_account_reference TEXT,
    settlement_environment VARCHAR(16)
        CHECK (settlement_environment IS NULL OR settlement_environment IN ('test', 'production')),
    accepted_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    payload JSONB NOT NULL CHECK (jsonb_typeof(payload) = 'object'),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_cloud_orders_quote_revision UNIQUE (quote_id, quote_revision)
);

CREATE INDEX IF NOT EXISTS idx_cloud_orders_quote
    ON cloud_orders (quote_id, quote_revision);
CREATE INDEX IF NOT EXISTS idx_cloud_orders_customer
    ON cloud_orders (customer_account_branch_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_cloud_orders_invoice
    ON cloud_orders (invoice_id)
    WHERE invoice_id IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_cloud_orders_session
    ON cloud_orders (processor_session_id)
    WHERE processor_session_id IS NOT NULL;
