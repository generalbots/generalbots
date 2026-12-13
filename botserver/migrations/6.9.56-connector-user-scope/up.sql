-- #3580 — a connector grant belongs to the workspace (org) and to the user
-- who connected it. A connector id is not a capability: without the owning
-- user a second admin of the same workspace could reuse the grant.
--
-- Rows created before this column stay NULL and are therefore unreachable:
-- a grant with no recorded owner must never become every admin's grant.
ALTER TABLE connector_connections ADD COLUMN IF NOT EXISTS user_id UUID;

CREATE INDEX IF NOT EXISTS idx_connector_connections_org_user
    ON connector_connections (org_id, user_id);
