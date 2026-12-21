DROP INDEX IF EXISTS idx_signup_cleanup_audit_resource;
DROP INDEX IF EXISTS idx_signup_cleanup_audit_attempt;
DROP TABLE IF EXISTS signup_provisional_cleanup_audit;
DROP INDEX IF EXISTS idx_signup_attempts_cleanup;
ALTER TABLE signup_attempts
    DROP COLUMN IF EXISTS cleanup_error,
    DROP COLUMN IF EXISTS cleanup_attempted_at,
    DROP COLUMN IF EXISTS cleanup_state,
    DROP COLUMN IF EXISTS allocation_started_at;
