-- #4647 — durable per-organization platform LLM budget and usage ledger.
--
-- `llm_budget_accounts` holds the locked current-day/current-month counters
-- (committed usage + in-flight reservations) and the resolved plan limits.
-- `llm_budget_reservations` records every turn (platform, BYOK or user
-- subscription) with organization, branch, bot, day/month, model/provider and
-- settled input/output tokens + cost. Platform-paid calls reserve before the
-- provider request and settle real usage after it; BYOK/subscription calls are
-- recorded without consuming the platform allowance.

CREATE TABLE IF NOT EXISTS llm_budget_accounts (
    org_id UUID PRIMARY KEY REFERENCES organizations(org_id) ON DELETE CASCADE,
    plan_id VARCHAR(64) NOT NULL,
    day_start DATE NOT NULL DEFAULT CURRENT_DATE,
    month_start DATE NOT NULL DEFAULT DATE_TRUNC('month', CURRENT_DATE)::date,
    tokens_used_day BIGINT NOT NULL DEFAULT 0,
    tokens_reserved_day BIGINT NOT NULL DEFAULT 0,
    tokens_used_month BIGINT NOT NULL DEFAULT 0,
    tokens_reserved_month BIGINT NOT NULL DEFAULT 0,
    spend_micros_used_day BIGINT NOT NULL DEFAULT 0,
    spend_micros_reserved_day BIGINT NOT NULL DEFAULT 0,
    spend_micros_used_month BIGINT NOT NULL DEFAULT 0,
    spend_micros_reserved_month BIGINT NOT NULL DEFAULT 0,
    tokens_limit_day BIGINT,
    tokens_limit_month BIGINT,
    spend_micros_limit_day BIGINT,
    spend_micros_limit_month BIGINT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT llm_budget_accounts_counters_nonnegative CHECK (
        tokens_used_day >= 0 AND tokens_reserved_day >= 0
        AND tokens_used_month >= 0 AND tokens_reserved_month >= 0
        AND spend_micros_used_day >= 0 AND spend_micros_reserved_day >= 0
        AND spend_micros_used_month >= 0 AND spend_micros_reserved_month >= 0
    )
);

CREATE TABLE IF NOT EXISTS llm_budget_reservations (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    operation_id VARCHAR(128) NOT NULL UNIQUE,
    org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    branch_id UUID NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    bot_id UUID NOT NULL,
    plan_id VARCHAR(64) NOT NULL,
    billable_source VARCHAR(24) NOT NULL DEFAULT 'platform',
    model VARCHAR(200) NOT NULL DEFAULT '',
    provider VARCHAR(64) NOT NULL DEFAULT '',
    reserved_tokens BIGINT NOT NULL DEFAULT 0,
    reserved_micros BIGINT NOT NULL DEFAULT 0,
    input_tokens BIGINT NOT NULL DEFAULT 0,
    output_tokens BIGINT NOT NULL DEFAULT 0,
    cost_micros BIGINT NOT NULL DEFAULT 0,
    estimated_cost BOOLEAN NOT NULL DEFAULT FALSE,
    state VARCHAR(16) NOT NULL DEFAULT 'reserved',
    usage_day DATE NOT NULL DEFAULT CURRENT_DATE,
    usage_month DATE NOT NULL DEFAULT DATE_TRUNC('month', CURRENT_DATE)::date,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    settled_at TIMESTAMPTZ,
    CONSTRAINT llm_budget_reservations_state_valid
        CHECK (state IN ('reserved', 'settled', 'released')),
    CONSTRAINT llm_budget_reservations_source_valid
        CHECK (billable_source IN ('platform', 'byok', 'user_subscription')),
    CONSTRAINT llm_budget_reservations_units_nonnegative CHECK (
        reserved_tokens >= 0 AND reserved_micros >= 0
        AND input_tokens >= 0 AND output_tokens >= 0 AND cost_micros >= 0
    )
);

CREATE INDEX IF NOT EXISTS idx_llm_budget_reservations_org_day
    ON llm_budget_reservations(org_id, usage_day, state);
CREATE INDEX IF NOT EXISTS idx_llm_budget_reservations_org_month
    ON llm_budget_reservations(org_id, usage_month, state);
CREATE INDEX IF NOT EXISTS idx_llm_budget_reservations_org_bot
    ON llm_budget_reservations(org_id, bot_id, usage_month, state);

-- Backfill an account row for each existing organization using the catalog
-- plan stored in billing_recurring.description (no plan column exists there).
WITH org_plan AS (
    SELECT
        o.org_id,
        CASE
            WHEN lower(COALESCE(br.description, '')) LIKE '%private%' THEN 'private-cloud'
            WHEN lower(COALESCE(br.description, '')) LIKE '%standard%'
              OR lower(COALESCE(br.description, '')) LIKE '%shared%'
              OR COALESCE(br.amount, 0) > 0 THEN 'shared'
            ELSE 'free'
        END AS plan_id
    FROM organizations o
    LEFT JOIN LATERAL (
        SELECT r.description, r.amount
        FROM billing_recurring r
        WHERE r.status IN ('active', 'trialing')
          AND (r.org_id = o.org_id OR r.branch_id IN (SELECT b.id FROM branches b WHERE b.org_id = o.org_id))
        ORDER BY r.created_at DESC
        LIMIT 1
    ) br ON TRUE
)
INSERT INTO llm_budget_accounts (
    org_id, plan_id, tokens_limit_day, tokens_limit_month,
    spend_micros_limit_day, spend_micros_limit_month
)
SELECT
    p.org_id,
    p.plan_id,
    CASE p.plan_id WHEN 'free' THEN 50000 WHEN 'shared' THEN 200000 END,
    CASE p.plan_id WHEN 'free' THEN 500000 WHEN 'shared' THEN 2000000 END,
    CASE p.plan_id WHEN 'free' THEN 200000 WHEN 'shared' THEN 1000000 END,
    CASE p.plan_id WHEN 'free' THEN 2000000 WHEN 'shared' THEN 10000000 END
FROM org_plan p
ON CONFLICT (org_id) DO NOTHING;
