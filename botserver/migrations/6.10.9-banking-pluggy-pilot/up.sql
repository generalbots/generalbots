-- #4388 — provider-managed consent references for the Pluggy Open Finance
-- pilot. The base consent table may already carry these additive columns on
-- fresh installs; this migration keeps upgraded workspaces aligned. Credentials
-- stay exclusively in ConnectionVault; only opaque provider references live
-- here alongside the existing account selection and read-only scopes.

ALTER TABLE banking_consents
    ADD COLUMN IF NOT EXISTS provider_item_id TEXT;
ALTER TABLE banking_consents
    ADD COLUMN IF NOT EXISTS provider_connector_id TEXT;
ALTER TABLE banking_consents
    ADD COLUMN IF NOT EXISTS provider_consent_id TEXT;
ALTER TABLE banking_consents
    ADD COLUMN IF NOT EXISTS pending_approval BOOLEAN NOT NULL DEFAULT FALSE;

CREATE INDEX IF NOT EXISTS idx_banking_consents_provider_item
    ON banking_consents(provider_slug, provider_item_id)
    WHERE provider_item_id IS NOT NULL;
