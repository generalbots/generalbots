DROP TABLE IF EXISTS scale_job_results;
DROP TABLE IF EXISTS scale_enrollment_tokens;
DROP TABLE IF EXISTS scale_auth_keys;
DROP TABLE IF EXISTS scale_workers;
ALTER TABLE scale_jobs DROP COLUMN IF EXISTS payload;
ALTER TABLE scale_sessions DROP COLUMN IF EXISTS email;
ALTER TABLE scale_sessions DROP COLUMN IF EXISTS username;
ALTER TABLE scale_hosts DROP COLUMN IF EXISTS auth_token_hash;
