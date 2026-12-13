DROP INDEX IF EXISTS idx_connector_connections_org_user;
ALTER TABLE connector_connections DROP COLUMN IF EXISTS user_id;
