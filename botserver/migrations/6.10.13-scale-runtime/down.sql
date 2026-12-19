DROP TABLE IF EXISTS scale_enrollment_tokens;
DROP TABLE IF EXISTS scale_auth_keys;
DROP TABLE IF EXISTS scale_workers;
ALTER TABLE scale_jobs DROP COLUMN IF EXISTS payload;
