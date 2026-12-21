-- #4649 — signup provisional resource cleanup and deferred allocation.
--
-- Public signup attempts no longer create organizations, branches, bots,
-- contacts, subscriptions, invoices or workspaces before the email address is
-- verified. Legacy in-flight attempts that already allocated rows are cleaned
-- up idempotently and every cleanup action is recorded in the audit table.

ALTER TABLE signup_attempts
    ADD COLUMN IF NOT EXISTS allocation_started_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS cleanup_state TEXT NOT NULL DEFAULT 'none',
    ADD COLUMN IF NOT EXISTS cleanup_attempted_at TIMESTAMPTZ,
    ADD COLUMN IF NOT EXISTS cleanup_error TEXT;

CREATE INDEX IF NOT EXISTS idx_signup_attempts_cleanup
    ON signup_attempts (cleanup_state, expires_at)
    WHERE cleanup_state <> 'cleaned';

CREATE TABLE IF NOT EXISTS signup_provisional_cleanup_audit (
    id UUID PRIMARY KEY,
    attempt_id UUID NOT NULL REFERENCES signup_attempts(id) ON DELETE CASCADE,
    resource_type TEXT NOT NULL,
    resource_id UUID,
    resource_ref TEXT,
    action TEXT NOT NULL,
    reason TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_signup_cleanup_audit_attempt
    ON signup_provisional_cleanup_audit (attempt_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_signup_cleanup_audit_resource
    ON signup_provisional_cleanup_audit (resource_type, resource_id);
