-- #4645 — durable, shared per-organization quota metering.
--
-- One row per (organization, metric, window). Daily metrics use the UTC day
-- start as `window_start`, hourly metrics use the UTC hour start, and gauge
-- metrics (storage, bots, users, KB documents, apps) use the epoch. Because
-- the window is part of the key, a day/hour rollover starts a fresh zero row
-- without a background reset job, and every replica sees the same counters.
CREATE TABLE IF NOT EXISTS billing_quota_usage (
    org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    metric VARCHAR(64) NOT NULL,
    window_start TIMESTAMPTZ NOT NULL,
    branch_id UUID REFERENCES branches(id) ON DELETE SET NULL,
    usage BIGINT NOT NULL DEFAULT 0 CHECK (usage >= 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (org_id, metric, window_start)
);

CREATE INDEX IF NOT EXISTS idx_billing_quota_usage_org_metric
    ON billing_quota_usage(org_id, metric);
