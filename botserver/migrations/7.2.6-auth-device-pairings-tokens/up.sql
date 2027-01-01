-- #4638 — extend the canonical device pairing schema with request metadata,
-- explicit approval state and rotating Free AI refresh tokens. Keeps the
-- single `auth_device_pairings` / `auth_device_grants` schema introduced by
-- `7.2.6-auth-device-pairings`; no parallel device tables.

ALTER TABLE auth_device_pairings
    ADD COLUMN IF NOT EXISTS cancelled_at TIMESTAMPTZ NULL,
    ADD COLUMN IF NOT EXISTS source VARCHAR(16) NOT NULL DEFAULT 'owner',
    ADD COLUMN IF NOT EXISTS device_platform VARCHAR(120) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS user_agent TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS ip_address VARCHAR(64) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS approver_user_agent TEXT NULL,
    ADD COLUMN IF NOT EXISTS approver_ip VARCHAR(64) NULL;

UPDATE auth_device_pairings SET status = 'claimed' WHERE status = 'consumed';
UPDATE auth_device_pairings SET status = 'approved'
 WHERE status = 'pending' AND expires_at > NOW();

ALTER TABLE auth_device_pairings DROP CONSTRAINT IF EXISTS ck_auth_device_pairings_status;
ALTER TABLE auth_device_pairings ADD CONSTRAINT ck_auth_device_pairings_status
    CHECK (status IN ('pending', 'approved', 'claimed', 'consumed', 'denied', 'cancelled', 'expired'));

DROP INDEX IF EXISTS uq_auth_device_pairings_active;
CREATE UNIQUE INDEX IF NOT EXISTS uq_auth_device_pairings_active
    ON auth_device_pairings (user_id, purpose)
    WHERE status IN ('pending', 'approved');

ALTER TABLE auth_device_grants
    ADD COLUMN IF NOT EXISTS refresh_token_hash VARCHAR(64) NULL,
    ADD COLUMN IF NOT EXISTS refresh_expires_at TIMESTAMPTZ NULL,
    ADD COLUMN IF NOT EXISTS platform VARCHAR(120) NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS user_agent TEXT NOT NULL DEFAULT '',
    ADD COLUMN IF NOT EXISTS ip_address VARCHAR(64) NOT NULL DEFAULT '';

CREATE UNIQUE INDEX IF NOT EXISTS uq_auth_device_grants_refresh_hash
    ON auth_device_grants (refresh_token_hash)
    WHERE refresh_token_hash IS NOT NULL;
