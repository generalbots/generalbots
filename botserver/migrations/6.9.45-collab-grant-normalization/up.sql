-- #3371 — existing collab grants are case-sensitive.
--
-- `resource_permissions.grantee_id` was written verbatim from the Share
-- dialog, so `User2@Example.com` and `user2@example.com` were two different
-- principals and every lookup (`grantee_id = caller_email`) compared bytes.
-- Canonicalize the rows that already exist: one row per (resource, lowercased
-- email), preferring the strongest role so a duplicate editor row can never
-- shadow the owner grant the resource needs.
WITH ranked AS (
    SELECT
        ctid,
        ROW_NUMBER() OVER (
            PARTITION BY resource_type, resource_id, lower(btrim(grantee_id))
            ORDER BY CASE role
                         WHEN 'owner' THEN 0
                         WHEN 'editor' THEN 1
                         WHEN 'commenter' THEN 2
                         WHEN 'viewer' THEN 3
                         ELSE 4
                     END,
                     created_at
        ) AS rn
    FROM resource_permissions
    WHERE grantee_type = 'user'
)
DELETE FROM resource_permissions p
USING ranked r
WHERE p.ctid = r.ctid
  AND r.rn > 1;

UPDATE resource_permissions
SET grantee_id = lower(btrim(grantee_id)),
    updated_at = NOW()
WHERE grantee_type = 'user'
  AND grantee_id <> lower(btrim(grantee_id));

-- The same normalization applies to the audit trail's actor identity and the
-- `created_by` column of share links, so the display and the policy agree.
UPDATE resource_links
SET created_by = lower(btrim(created_by))
WHERE created_by IS NOT NULL
  AND created_by <> lower(btrim(created_by));
