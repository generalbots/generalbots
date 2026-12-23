DROP INDEX IF EXISTS uq_storage_quotas_org;

ALTER TABLE storage_quotas DROP COLUMN IF EXISTS updated_at;
ALTER TABLE storage_quotas DROP COLUMN IF EXISTS reserved_bytes;
ALTER TABLE storage_quotas DROP COLUMN IF EXISTS unlimited;
ALTER TABLE storage_quotas DROP COLUMN IF EXISTS plan_id;
ALTER TABLE storage_quotas DROP COLUMN IF EXISTS branch_id;
ALTER TABLE storage_quotas DROP COLUMN IF EXISTS org_id;
