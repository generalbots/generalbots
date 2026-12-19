-- #4469 — assessment of pre-checkpoint VM-hour usage records.
-- Read-only: keeps every original metering_usage row intact for independent
-- reconciliation before any billing correction is considered. Not part of
-- release tests or runtime code.
BEGIN TRANSACTION READ ONLY;

-- 1. Snapshot of historical unverified rows (no vm_instance_id checkpoint).
SELECT
    COUNT(*) AS legacy_rows,
    COALESCE(SUM(amount), 0)::float8 AS legacy_raw_hours,
    MIN(period_start) AS first_period_start,
    MAX(period_end) AS last_period_end
FROM metering_usage
WHERE meter = 'vm_hours' AND vm_instance_id IS NULL;

-- 2. Historical rows grouped by project and environment for manual review.
SELECT
    org_id,
    project_id,
    env,
    COUNT(*) AS legacy_rows,
    COALESCE(SUM(amount), 0)::float8 AS legacy_raw_hours
FROM metering_usage
WHERE meter = 'vm_hours' AND vm_instance_id IS NULL
GROUP BY org_id, project_id, env
ORDER BY org_id, project_id, env;

-- 3. Verified checkpoint rows used by reporting and caps in parallel.
SELECT
    org_id,
    project_id,
    env,
    COUNT(*) AS verified_rows,
    COALESCE(SUM(amount), 0)::float8 AS verified_hours
FROM metering_usage
WHERE meter = 'vm_hours' AND vm_instance_id IS NOT NULL
GROUP BY org_id, project_id, env
ORDER BY org_id, project_id, env;

COMMIT;
