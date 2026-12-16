-- #3631 — dashboards created before tenant scoping carry the nil branch sentinel.
-- The CRUD/list path now filters by the caller's branch/org, so backfill the
-- real tenant from the bot the dashboard belongs to. Idempotent.
UPDATE dashboards AS d
SET branch_id = b.branch_id,
    org_id = b.org_id
FROM bots AS b
WHERE d.bot_id = b.id
  AND (d.branch_id = '00000000-0000-0000-0000-000000000000'
       OR d.org_id <> b.org_id);
