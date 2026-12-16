-- 6.9.100-ai-subscriptions
-- #4240: provider-sold AI subscriptions. Offers are provider-owned Products
-- SKUs with immutable approved rate revisions, subscriptions lock a revision,
-- credit buckets carry included/top-up balances, and the usage ledger has a
-- durable per-replica idempotency key (operation_id, metric_component).
-- Accepted AI quantities are also posted to the persistent `metering_usage`
-- sink with ai_* meter names; VM hours from #769 are never converted.

CREATE TABLE IF NOT EXISTS ai_offers (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    provider_org_id UUID NOT NULL,
    provider_branch_id UUID NOT NULL,
    product_id UUID,
    sku VARCHAR(128) NOT NULL,
    name VARCHAR(255) NOT NULL,
    description TEXT,
    status VARCHAR(16) NOT NULL DEFAULT 'draft',
    current_revision INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_offers_provider_sku UNIQUE (provider_org_id, sku),
    CONSTRAINT ai_offers_sku_not_blank CHECK (length(btrim(sku)) > 0),
    CONSTRAINT ai_offers_name_not_blank CHECK (length(btrim(name)) > 0)
);
CREATE INDEX IF NOT EXISTS idx_ai_offers_provider_status
    ON ai_offers(provider_org_id, status);

CREATE TABLE IF NOT EXISTS ai_offer_revisions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    offer_id UUID NOT NULL REFERENCES ai_offers(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    billable_unit VARCHAR(32) NOT NULL,
    model_class VARCHAR(64) NOT NULL,
    measure_input BOOLEAN NOT NULL DEFAULT FALSE,
    measure_output BOOLEAN NOT NULL DEFAULT FALSE,
    allowance_mode VARCHAR(16) NOT NULL DEFAULT 'limited',
    included_units BIGINT,
    reset_period VARCHAR(16) NOT NULL DEFAULT 'monthly',
    reset_timezone VARCHAR(64) NOT NULL DEFAULT 'UTC',
    prepaid_pack_units BIGINT,
    prepaid_pack_sku VARCHAR(128),
    prepaid_pack_price_micros BIGINT,
    prepaid_expiry_days INTEGER,
    prepaid_expiry_policy VARCHAR(32) NOT NULL DEFAULT 'never',
    hard_cap_units BIGINT,
    overage_opt_in_allowed BOOLEAN NOT NULL DEFAULT FALSE,
    overage_rate_micros_per_unit BIGINT,
    wholesale_cost_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    retail_price_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    platform_fee_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    currency VARCHAR(3) NOT NULL,
    entitlement VARCHAR(128) NOT NULL,
    approved_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_offer_revisions_offer_revision UNIQUE (offer_id, revision),
    CONSTRAINT ai_offer_revisions_included_nonnegative
        CHECK (included_units IS NULL OR included_units >= 0),
    CONSTRAINT ai_offer_revisions_hard_cap_positive
        CHECK (hard_cap_units IS NULL OR hard_cap_units > 0),
    CONSTRAINT ai_offer_revisions_rates_nonnegative
        CHECK (overage_rate_micros_per_unit IS NULL OR overage_rate_micros_per_unit >= 0),
    CONSTRAINT ai_offer_revisions_costs_nonnegative
        CHECK (wholesale_cost_micros_per_unit >= 0
           AND retail_price_micros_per_unit >= 0
           AND platform_fee_micros_per_unit >= 0),
    CONSTRAINT ai_offer_revisions_currency_len CHECK (length(currency) = 3)
);
CREATE INDEX IF NOT EXISTS idx_ai_offer_revisions_offer
    ON ai_offer_revisions(offer_id, revision DESC);

CREATE TABLE IF NOT EXISTS ai_credit_packs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    offer_id UUID NOT NULL REFERENCES ai_offers(id) ON DELETE CASCADE,
    provider_org_id UUID NOT NULL,
    sku VARCHAR(128) NOT NULL,
    name VARCHAR(255) NOT NULL,
    units BIGINT NOT NULL,
    price_micros BIGINT NOT NULL,
    currency VARCHAR(3) NOT NULL,
    expiry_days INTEGER,
    expiry_policy VARCHAR(32) NOT NULL DEFAULT 'never',
    status VARCHAR(16) NOT NULL DEFAULT 'published',
    revision INTEGER NOT NULL DEFAULT 1,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_credit_packs_provider_sku UNIQUE (provider_org_id, sku),
    CONSTRAINT ai_credit_packs_units_positive CHECK (units > 0),
    CONSTRAINT ai_credit_packs_price_nonnegative CHECK (price_micros >= 0),
    CONSTRAINT ai_credit_packs_currency_len CHECK (length(currency) = 3)
);
CREATE INDEX IF NOT EXISTS idx_ai_credit_packs_offer
    ON ai_credit_packs(offer_id, status);

CREATE TABLE IF NOT EXISTS ai_subscriptions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_org_id UUID NOT NULL,
    customer_branch_id UUID NOT NULL,
    seller_org_id UUID NOT NULL,
    offer_id UUID NOT NULL REFERENCES ai_offers(id),
    rate_revision_id UUID NOT NULL REFERENCES ai_offer_revisions(id),
    bot_id UUID NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    allowance_mode VARCHAR(16) NOT NULL DEFAULT 'limited',
    included_units BIGINT,
    hard_cap_units BIGINT,
    reset_period VARCHAR(16) NOT NULL DEFAULT 'monthly',
    reset_timezone VARCHAR(64) NOT NULL DEFAULT 'UTC',
    overage_consent BOOLEAN NOT NULL DEFAULT FALSE,
    overage_consent_at TIMESTAMPTZ,
    period_start TIMESTAMPTZ NOT NULL,
    period_end TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_subscriptions_period_valid CHECK (period_end > period_start)
);
CREATE INDEX IF NOT EXISTS idx_ai_subscriptions_customer
    ON ai_subscriptions(customer_org_id, customer_branch_id, status);
CREATE INDEX IF NOT EXISTS idx_ai_subscriptions_seller
    ON ai_subscriptions(seller_org_id, status);

CREATE TABLE IF NOT EXISTS ai_quotes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    offer_id UUID NOT NULL REFERENCES ai_offers(id),
    offer_revision_id UUID NOT NULL REFERENCES ai_offer_revisions(id),
    provider_org_id UUID NOT NULL,
    customer_org_id UUID,
    billable_unit VARCHAR(32) NOT NULL,
    model_class VARCHAR(64) NOT NULL,
    allowance_mode VARCHAR(16) NOT NULL,
    included_units BIGINT,
    reset_period VARCHAR(16) NOT NULL,
    reset_timezone VARCHAR(64) NOT NULL,
    prepaid_pack_units BIGINT,
    prepaid_pack_sku VARCHAR(128),
    prepaid_expiry_policy VARCHAR(32) NOT NULL,
    hard_cap_units BIGINT,
    overage_opt_in_allowed BOOLEAN NOT NULL DEFAULT FALSE,
    overage_rate_micros_per_unit BIGINT,
    wholesale_cost_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    retail_price_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    platform_fee_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    currency VARCHAR(3) NOT NULL,
    entitlement VARCHAR(128) NOT NULL,
    quantity BIGINT NOT NULL,
    total_micros BIGINT NOT NULL,
    advertised_unlimited BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_quotes_quantity_positive CHECK (quantity > 0),
    CONSTRAINT ai_quotes_total_nonnegative CHECK (total_micros >= 0),
    CONSTRAINT ai_quotes_capped_not_unlimited
        CHECK (NOT (hard_cap_units IS NOT NULL AND advertised_unlimited))
);
CREATE INDEX IF NOT EXISTS idx_ai_quotes_offer ON ai_quotes(offer_id, created_at DESC);

CREATE TABLE IF NOT EXISTS ai_credit_buckets (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    subscription_id UUID NOT NULL REFERENCES ai_subscriptions(id) ON DELETE CASCADE,
    customer_org_id UUID NOT NULL,
    seller_org_id UUID NOT NULL,
    offer_id UUID,
    kind VARCHAR(16) NOT NULL,
    source_reference VARCHAR(255),
    total_units BIGINT NOT NULL,
    remaining_units BIGINT NOT NULL,
    reserved_units BIGINT NOT NULL DEFAULT 0,
    consumed_units BIGINT NOT NULL DEFAULT 0,
    period_start TIMESTAMPTZ NOT NULL,
    period_end TIMESTAMPTZ NOT NULL,
    expires_at TIMESTAMPTZ,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    idempotency_key VARCHAR(255) UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_credit_buckets_kind_valid
        CHECK (kind IN ('included', 'prepaid', 'adjustment')),
    CONSTRAINT ai_credit_buckets_units_valid
        CHECK (total_units >= 0 AND remaining_units >= 0
           AND reserved_units >= 0 AND consumed_units >= 0
           AND remaining_units + reserved_units + consumed_units = total_units)
);
CREATE INDEX IF NOT EXISTS idx_ai_credit_buckets_subscription
    ON ai_credit_buckets(subscription_id, status, kind);
CREATE INDEX IF NOT EXISTS idx_ai_credit_buckets_customer
    ON ai_credit_buckets(customer_org_id, seller_org_id, status);

CREATE TABLE IF NOT EXISTS ai_usage_ledger (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    operation_id VARCHAR(128) NOT NULL,
    metric_component VARCHAR(32) NOT NULL,
    customer_org_id UUID NOT NULL,
    customer_branch_id UUID NOT NULL,
    seller_org_id UUID NOT NULL,
    subscription_id UUID REFERENCES ai_subscriptions(id),
    bot_id UUID NOT NULL,
    model_id VARCHAR(128) NOT NULL,
    model_class VARCHAR(64) NOT NULL,
    offer_id UUID,
    offer_revision_id UUID,
    billable_source_type VARCHAR(24) NOT NULL,
    billable_source_id VARCHAR(255) NOT NULL,
    source_timestamp TIMESTAMPTZ NOT NULL,
    reserved_units BIGINT NOT NULL DEFAULT 0,
    accepted_units BIGINT,
    state VARCHAR(24) NOT NULL DEFAULT 'reserved',
    rating_policy JSONB NOT NULL DEFAULT '{}'::jsonb,
    period_start TIMESTAMPTZ NOT NULL,
    period_end TIMESTAMPTZ NOT NULL,
    currency VARCHAR(3) NOT NULL DEFAULT 'USD',
    overage_rate_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    platform_fee_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    charge_micros BIGINT NOT NULL DEFAULT 0,
    platform_fee_micros BIGINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_usage_ledger_operation_component UNIQUE (operation_id, metric_component),
    CONSTRAINT ai_usage_ledger_units_nonnegative
        CHECK (reserved_units >= 0 AND (accepted_units IS NULL OR accepted_units >= 0)),
    CONSTRAINT ai_usage_ledger_state_valid
        CHECK (state IN ('reserved', 'settled', 'released', 'cancelled', 'pending_review')),
    CONSTRAINT ai_usage_ledger_source_valid
        CHECK (billable_source_type IN ('byok', 'provider_paid', 'platform_fee'))
);
CREATE INDEX IF NOT EXISTS idx_ai_usage_ledger_subscription
    ON ai_usage_ledger(subscription_id, period_start, state);
CREATE INDEX IF NOT EXISTS idx_ai_usage_ledger_seller
    ON ai_usage_ledger(seller_org_id, period_start, state);

CREATE TABLE IF NOT EXISTS ai_usage_allocations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ledger_id UUID NOT NULL REFERENCES ai_usage_ledger(id) ON DELETE CASCADE,
    bucket_id UUID REFERENCES ai_credit_buckets(id),
    bucket_kind VARCHAR(16) NOT NULL,
    reserved_units BIGINT NOT NULL,
    accepted_units BIGINT NOT NULL DEFAULT 0,
    rate_micros_per_unit BIGINT NOT NULL DEFAULT 0,
    charge_micros BIGINT NOT NULL DEFAULT 0,
    allocation_order INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_usage_allocations_order_nonnegative CHECK (allocation_order >= 0),
    CONSTRAINT ai_usage_allocations_units_valid
        CHECK (reserved_units >= 0 AND accepted_units >= 0 AND accepted_units <= reserved_units),
    CONSTRAINT ai_usage_allocations_kind_valid
        CHECK (bucket_kind IN ('included', 'prepaid', 'overage'))
);
CREATE INDEX IF NOT EXISTS idx_ai_usage_allocations_ledger
    ON ai_usage_allocations(ledger_id);
CREATE INDEX IF NOT EXISTS idx_ai_usage_allocations_bucket
    ON ai_usage_allocations(bucket_id);

CREATE TABLE IF NOT EXISTS ai_topup_settlements (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    processor VARCHAR(32) NOT NULL,
    environment VARCHAR(24) NOT NULL,
    settlement_account VARCHAR(128) NOT NULL DEFAULT 'default',
    payment_id VARCHAR(255) NOT NULL,
    customer_org_id UUID NOT NULL,
    provider_org_id UUID NOT NULL,
    subscription_id UUID NOT NULL REFERENCES ai_subscriptions(id),
    pack_id UUID NOT NULL REFERENCES ai_credit_packs(id),
    bucket_id UUID NOT NULL REFERENCES ai_credit_buckets(id),
    units BIGINT NOT NULL,
    amount_micros BIGINT NOT NULL,
    currency VARCHAR(3) NOT NULL,
    status VARCHAR(16) NOT NULL DEFAULT 'posted',
    paid_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_topup_settlements_payment UNIQUE
        (processor, environment, settlement_account, payment_id),
    CONSTRAINT ai_topup_settlements_units_positive CHECK (units > 0),
    CONSTRAINT ai_topup_settlements_amount_nonnegative CHECK (amount_micros >= 0)
);
CREATE INDEX IF NOT EXISTS idx_ai_topup_settlements_customer
    ON ai_topup_settlements(customer_org_id, provider_org_id, paid_at DESC);

CREATE TABLE IF NOT EXISTS ai_credit_adjustments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    settlement_id UUID REFERENCES ai_topup_settlements(id),
    bucket_id UUID REFERENCES ai_credit_buckets(id),
    subscription_id UUID NOT NULL REFERENCES ai_subscriptions(id),
    customer_org_id UUID NOT NULL,
    seller_org_id UUID NOT NULL,
    kind VARCHAR(16) NOT NULL,
    units_delta BIGINT NOT NULL,
    currency VARCHAR(3),
    reason TEXT NOT NULL,
    actor_user_id UUID,
    idempotency_key VARCHAR(255) NOT NULL UNIQUE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT ai_credit_adjustments_kind_valid
        CHECK (kind IN ('refund', 'expiry', 'correction')),
    CONSTRAINT ai_credit_adjustments_reason_not_blank CHECK (length(btrim(reason)) > 0)
);
CREATE INDEX IF NOT EXISTS idx_ai_credit_adjustments_subscription
    ON ai_credit_adjustments(subscription_id, created_at DESC);
