-- #4651 — explicit plan identity and over-limit reconciliation.
--
-- Plan enforcement must not depend on free-text `description` alone. Every new
-- recurring contract writes the canonical `plan_key` (`free`, `shared`,
-- `private-cloud`); existing rows are backfilled only when the description
-- names exactly one plan. Ambiguous/unknown rows stay NULL and are recorded in
-- `entitlement_plan_review` so resolution fails closed until reviewed.

ALTER TABLE billing_recurring
    ADD COLUMN IF NOT EXISTS plan_key VARCHAR(64);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'billing_recurring_plan_key_check'
    ) THEN
        ALTER TABLE billing_recurring
            ADD CONSTRAINT billing_recurring_plan_key_check
            CHECK (plan_key IS NULL OR plan_key IN ('free', 'shared', 'private-cloud'));
    END IF;
END $$;

UPDATE billing_recurring
SET plan_key = CASE
    WHEN lower(COALESCE(description, '')) LIKE '%private%' THEN 'private-cloud'
    WHEN lower(COALESCE(description, '')) LIKE '%standard%'
      OR lower(COALESCE(description, '')) LIKE '%shared%' THEN 'shared'
    WHEN lower(COALESCE(description, '')) LIKE '%free%' THEN 'free'
    ELSE NULL
END
WHERE plan_key IS NULL
  AND (
      lower(COALESCE(description, '')) LIKE '%private%'
      OR lower(COALESCE(description, '')) LIKE '%standard%'
      OR lower(COALESCE(description, '')) LIKE '%shared%'
      OR lower(COALESCE(description, '')) LIKE '%free%'
  )
  AND NOT (
      (lower(COALESCE(description, '')) LIKE '%private%'
       AND (lower(COALESCE(description, '')) LIKE '%standard%'
            OR lower(COALESCE(description, '')) LIKE '%shared%'
            OR lower(COALESCE(description, '')) LIKE '%free%'))
      OR (lower(COALESCE(description, '')) LIKE '%free%'
          AND (lower(COALESCE(description, '')) LIKE '%standard%'
               OR lower(COALESCE(description, '')) LIKE '%shared%'))
  );

CREATE TABLE IF NOT EXISTS entitlement_plan_review (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID REFERENCES organizations(org_id) ON DELETE CASCADE,
    branch_id UUID REFERENCES branches(id) ON DELETE CASCADE,
    subscription_id UUID REFERENCES billing_recurring(id) ON DELETE CASCADE,
    reason VARCHAR(64) NOT NULL,
    description TEXT,
    amount NUMERIC,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT entitlement_plan_review_subscription_reason UNIQUE (subscription_id, reason)
);

INSERT INTO entitlement_plan_review (
    org_id,
    branch_id,
    subscription_id,
    reason,
    description,
    amount
)
SELECT br.org_id, br.branch_id, br.id, 'missing_or_unknown_plan_key', br.description, br.amount
FROM billing_recurring br
WHERE br.plan_key IS NULL
  AND br.status IN ('active', 'trialing')
ON CONFLICT (subscription_id, reason) DO NOTHING;

-- Reconciliation report for organizations already above their plan limits.
-- Existing excess is grandfathered (status = 'grandfathered'); new growth is
-- blocked by the centralized entitlement checks because `used >= limit`.
CREATE TABLE IF NOT EXISTS organization_entitlement_overages (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL REFERENCES organizations(org_id) ON DELETE CASCADE,
    branch_id UUID REFERENCES branches(id) ON DELETE SET NULL,
    plan_key VARCHAR(64) NOT NULL,
    resource VARCHAR(64) NOT NULL,
    used BIGINT NOT NULL,
    plan_limit BIGINT,
    status VARCHAR(24) NOT NULL DEFAULT 'grandfathered',
    detected_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT organization_entitlement_overages_org_resource UNIQUE (org_id, resource)
);

WITH org_branch AS (
    SELECT o.org_id,
           (SELECT b.id FROM branches b WHERE b.org_id = o.org_id
            ORDER BY b.is_active DESC, b.created_at ASC LIMIT 1) AS branch_id
    FROM organizations o
    WHERE o.org_id <> '00000000-0000-0000-0000-000000000000'::uuid
),
org_plan AS (
    SELECT ob.org_id,
           ob.branch_id,
           COALESCE((
               SELECT br.plan_key
               FROM billing_recurring br
               JOIN branches b ON b.id = br.branch_id
               WHERE br.status IN ('active', 'trialing')
                 AND (br.branch_id = ob.branch_id OR b.org_id = ob.org_id)
                 AND br.plan_key IS NOT NULL
               ORDER BY CASE WHEN br.branch_id = ob.branch_id THEN 0 ELSE 1 END,
                        br.updated_at DESC, br.created_at DESC
               LIMIT 1
           ), 'free') AS plan_key
    FROM org_branch ob
),
usage AS (
    SELECT
        o.org_id,
        (SELECT COUNT(*) FROM bots b
         WHERE b.org_id = o.org_id AND COALESCE(b.is_active, true) = true) AS bots_used,
        (SELECT COUNT(*) FROM user_organizations u WHERE u.org_id = o.org_id)
          + (SELECT COUNT(*) FROM organization_invitations i
             WHERE i.org_id = o.org_id AND i.status = 'pending') AS users_used,
        (SELECT COUNT(*) FROM cloud_workspaces w WHERE w.org_id = o.org_id) AS workspaces_used,
        (SELECT COUNT(*) FROM generated_apps ga
         JOIN bots b ON b.id = ga.bot_id
         WHERE b.org_id = o.org_id AND COALESCE(ga.is_active, true) = true) AS apps_used,
        (SELECT COUNT(*) FROM drive_files df
         JOIN branches b ON b.id = df.branch_id
         WHERE b.org_id = o.org_id AND df.file_type IN ('kb', 'gbkb')
           AND COALESCE(df.file_path, '') NOT LIKE '.trash/%') AS kb_used
    FROM organizations o
    WHERE o.org_id <> '00000000-0000-0000-0000-000000000000'::uuid
),
limits AS (
    SELECT
        op.org_id,
        op.branch_id,
        op.plan_key,
        CASE op.plan_key WHEN 'private-cloud' THEN NULL WHEN 'shared' THEN 5 ELSE 1 END AS bots_limit,
        CASE op.plan_key WHEN 'private-cloud' THEN NULL WHEN 'shared' THEN 5 ELSE 1 END AS users_limit,
        CASE op.plan_key WHEN 'private-cloud' THEN NULL WHEN 'shared' THEN 5 ELSE 1 END AS workspaces_limit,
        CASE op.plan_key WHEN 'private-cloud' THEN NULL WHEN 'shared' THEN 5 ELSE NULL END AS apps_limit,
        CASE op.plan_key WHEN 'private-cloud' THEN NULL WHEN 'shared' THEN 100 ELSE 10 END AS kb_limit
    FROM org_plan op
)
INSERT INTO organization_entitlement_overages (
    org_id, branch_id, plan_key, resource, used, plan_limit, status, detected_at, updated_at
)
SELECT org_id, branch_id, plan_key, 'bots', bots_used, bots_limit, 'grandfathered', NOW(), NOW()
FROM limits l JOIN usage u USING (org_id)
WHERE bots_limit IS NOT NULL AND u.bots_used > l.bots_limit
UNION ALL
SELECT org_id, branch_id, plan_key, 'users', users_used, users_limit, 'grandfathered', NOW(), NOW()
FROM limits l JOIN usage u USING (org_id)
WHERE users_limit IS NOT NULL AND u.users_used > l.users_limit
UNION ALL
SELECT org_id, branch_id, plan_key, 'workspaces', workspaces_used, workspaces_limit, 'grandfathered', NOW(), NOW()
FROM limits l JOIN usage u USING (org_id)
WHERE workspaces_limit IS NOT NULL AND u.workspaces_used > l.workspaces_limit
UNION ALL
SELECT org_id, branch_id, plan_key, 'apps', apps_used, apps_limit, 'grandfathered', NOW(), NOW()
FROM limits l JOIN usage u USING (org_id)
WHERE apps_limit IS NOT NULL AND u.apps_used > l.apps_limit
UNION ALL
SELECT org_id, branch_id, plan_key, 'kb_documents', kb_used, kb_limit, 'grandfathered', NOW(), NOW()
FROM limits l JOIN usage u USING (org_id)
WHERE kb_limit IS NOT NULL AND u.kb_used > l.kb_limit
ON CONFLICT (org_id, resource) DO UPDATE SET
    branch_id = EXCLUDED.branch_id,
    plan_key = EXCLUDED.plan_key,
    used = EXCLUDED.used,
    plan_limit = EXCLUDED.plan_limit,
    status = 'grandfathered',
    updated_at = NOW();
