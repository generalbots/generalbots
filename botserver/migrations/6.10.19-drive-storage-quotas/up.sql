-- #4646 — authoritative per-organization Drive storage ledger.
--
-- `storage_quotas` originally existed only as a per-user/per-bot placeholder
-- and was never populated in production. Reuse it as the organization ledger
-- (one row per organization, `org_id` unique) so quota enforcement and the
-- quota API read one authoritative source instead of a server-wide constant.

CREATE TABLE IF NOT EXISTS storage_quotas (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id UUID REFERENCES users(id) ON DELETE CASCADE,
    bot_id UUID REFERENCES bots(id) ON DELETE CASCADE,
    quota_bytes BIGINT NOT NULL DEFAULT 5368709120,
    used_bytes BIGINT NOT NULL DEFAULT 0,
    warning_threshold_percent INTEGER DEFAULT 90,
    last_calculated_at TIMESTAMPTZ DEFAULT NOW(),
    CONSTRAINT unique_user_quota UNIQUE (user_id),
    CONSTRAINT unique_bot_quota UNIQUE (bot_id)
);

ALTER TABLE storage_quotas
    ADD COLUMN IF NOT EXISTS org_id UUID REFERENCES organizations(org_id) ON DELETE CASCADE;
ALTER TABLE storage_quotas
    ADD COLUMN IF NOT EXISTS branch_id UUID REFERENCES branches(id) ON DELETE CASCADE;
ALTER TABLE storage_quotas
    ADD COLUMN IF NOT EXISTS plan_id VARCHAR(64);
ALTER TABLE storage_quotas
    ADD COLUMN IF NOT EXISTS unlimited BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE storage_quotas
    ADD COLUMN IF NOT EXISTS reserved_bytes BIGINT NOT NULL DEFAULT 0;
ALTER TABLE storage_quotas
    ADD COLUMN IF NOT EXISTS updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW();

CREATE UNIQUE INDEX IF NOT EXISTS uq_storage_quotas_org
    ON storage_quotas (org_id) WHERE org_id IS NOT NULL;

-- Backfill one ledger row per existing organization from the catalog plan
-- stored in `billing_recurring.description` (the table has no plan column)
-- and the live `drive_files.file_size` index. Trashed objects are already
-- excluded from the organization's visible usage.
WITH org_usage AS (
    SELECT b.org_id, COALESCE(SUM(GREATEST(COALESCE(df.file_size, 0), 0)), 0)::bigint AS used
    FROM drive_files df
    JOIN branches b ON b.id = df.branch_id
    WHERE COALESCE(df.file_path, '') NOT LIKE '.trash/%'
    GROUP BY b.org_id
),
org_plan AS (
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
        WHERE r.org_id = o.org_id
          AND r.status IN ('active', 'trialing')
        ORDER BY r.created_at DESC
        LIMIT 1
    ) br ON TRUE
)
INSERT INTO storage_quotas (
    org_id,
    plan_id,
    quota_bytes,
    unlimited,
    used_bytes,
    reserved_bytes,
    warning_threshold_percent,
    last_calculated_at,
    updated_at
)
SELECT
    p.org_id,
    p.plan_id,
    CASE p.plan_id
        WHEN 'private-cloud' THEN 0
        WHEN 'shared' THEN 53687091200
        ELSE 20971520
    END,
    (p.plan_id = 'private-cloud'),
    COALESCE(u.used, 0),
    0,
    90,
    NOW(),
    NOW()
FROM org_plan p
LEFT JOIN org_usage u ON u.org_id = p.org_id
ON CONFLICT (org_id) WHERE org_id IS NOT NULL DO UPDATE SET
    plan_id = EXCLUDED.plan_id,
    quota_bytes = EXCLUDED.quota_bytes,
    unlimited = EXCLUDED.unlimited,
    used_bytes = EXCLUDED.used_bytes,
    reserved_bytes = 0,
    last_calculated_at = NOW(),
    updated_at = NOW();
