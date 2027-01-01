DROP INDEX IF EXISTS uq_auth_device_grants_refresh_hash;
ALTER TABLE auth_device_grants
    DROP COLUMN IF EXISTS ip_address,
    DROP COLUMN IF EXISTS user_agent,
    DROP COLUMN IF EXISTS platform,
    DROP COLUMN IF EXISTS refresh_expires_at,
    DROP COLUMN IF EXISTS refresh_token_hash;

DROP INDEX IF EXISTS uq_auth_device_pairings_active;
UPDATE auth_device_pairings SET status = 'consumed' WHERE status = 'claimed';
UPDATE auth_device_pairings SET status = 'pending' WHERE status = 'approved';
ALTER TABLE auth_device_pairings DROP CONSTRAINT IF EXISTS ck_auth_device_pairings_status;
ALTER TABLE auth_device_pairings ADD CONSTRAINT ck_auth_device_pairings_status
    CHECK (status IN ('pending', 'consumed', 'denied', 'cancelled', 'expired'));
CREATE UNIQUE INDEX IF NOT EXISTS uq_auth_device_pairings_active
    ON auth_device_pairings (user_id, purpose)
    WHERE status = 'pending';

ALTER TABLE auth_device_pairings
    DROP COLUMN IF EXISTS approver_ip,
    DROP COLUMN IF EXISTS approver_user_agent,
    DROP COLUMN IF EXISTS ip_address,
    DROP COLUMN IF EXISTS user_agent,
    DROP COLUMN IF EXISTS device_platform,
    DROP COLUMN IF EXISTS source,
    DROP COLUMN IF EXISTS cancelled_at;
