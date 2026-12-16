-- #4230 — resumable signup / first-bot setup.
--
-- A signup attempt is the durable owner of local account IDs, identity
-- verification state and the remaining setup stages. No password is stored:
-- `request_fingerprint` hashes only the non-secret selection fields.

CREATE TABLE IF NOT EXISTS signup_attempts (
    id UUID PRIMARY KEY,
    idempotency_key TEXT NOT NULL,
    resume_token_hash TEXT NOT NULL UNIQUE,
    request_fingerprint TEXT NOT NULL,
    email TEXT NOT NULL,
    display_name TEXT NOT NULL,
    bot_name TEXT NOT NULL,
    bot_slug TEXT NOT NULL,
    bot_host TEXT NOT NULL,
    provider TEXT,
    offer TEXT,
    plan TEXT NOT NULL,
    template TEXT,
    locale TEXT,
    request_summary JSONB NOT NULL DEFAULT '{}'::jsonb,
    status TEXT NOT NULL,
    verification_state TEXT NOT NULL,
    setup_stage TEXT NOT NULL,
    last_safe_error TEXT,
    support_reference TEXT NOT NULL,
    tenant_id UUID,
    org_id UUID,
    branch_id UUID,
    bot_id UUID,
    contact_id UUID,
    subscription_id UUID,
    invoice_id UUID,
    workspace_id UUID,
    directory_user_id TEXT,
    directory_identity_owned BOOLEAN NOT NULL DEFAULT FALSE,
    org_slug TEXT,
    bucket TEXT,
    provider_id UUID,
    provider_slug TEXT,
    customer_account_id UUID,
    first_bot_ready BOOLEAN NOT NULL DEFAULT FALSE,
    ready_at TIMESTAMPTZ,
    verified_at TIMESTAMPTZ,
    notification_count INTEGER NOT NULL DEFAULT 0,
    last_notification_at TIMESTAMPTZ,
    resend_window_started_at TIMESTAMPTZ,
    resend_count_in_window INTEGER NOT NULL DEFAULT 0,
    refresh_count INTEGER NOT NULL DEFAULT 0,
    retry_count INTEGER NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,
    completed_at TIMESTAMPTZ
);

CREATE INDEX IF NOT EXISTS idx_signup_attempts_email_lower
    ON signup_attempts (LOWER(email));
CREATE INDEX IF NOT EXISTS idx_signup_attempts_status
    ON signup_attempts (status);
CREATE INDEX IF NOT EXISTS idx_signup_attempts_expires
    ON signup_attempts (expires_at);
-- One active attempt per address: cancelled and expired attempts stay as
-- tombstones but must not block starting over.
CREATE UNIQUE INDEX IF NOT EXISTS idx_signup_attempts_one_per_email
    ON signup_attempts (LOWER(email))
    WHERE status NOT IN ('cancelled', 'expired');
CREATE UNIQUE INDEX IF NOT EXISTS idx_signup_attempts_active_idempotency
    ON signup_attempts (idempotency_key)
    WHERE status NOT IN ('cancelled', 'expired');

CREATE TABLE IF NOT EXISTS signup_attempt_stages (
    attempt_id UUID NOT NULL REFERENCES signup_attempts(id) ON DELETE CASCADE,
    stage TEXT NOT NULL,
    status TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    last_safe_error TEXT,
    started_at TIMESTAMPTZ,
    completed_at TIMESTAMPTZ,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    PRIMARY KEY (attempt_id, stage)
);

CREATE TABLE IF NOT EXISTS signup_address_reservations (
    host TEXT PRIMARY KEY,
    attempt_id UUID NOT NULL REFERENCES signup_attempts(id) ON DELETE CASCADE,
    bot_slug TEXT NOT NULL,
    status TEXT NOT NULL DEFAULT 'reserved',
    expires_at TIMESTAMPTZ NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_signup_address_reservations_attempt
    ON signup_address_reservations (attempt_id);
