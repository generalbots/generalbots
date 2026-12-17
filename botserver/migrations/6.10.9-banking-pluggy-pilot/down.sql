DROP INDEX IF EXISTS idx_banking_consents_provider_item;

ALTER TABLE banking_consents
    DROP COLUMN IF EXISTS pending_approval;
ALTER TABLE banking_consents
    DROP COLUMN IF EXISTS provider_consent_id;
ALTER TABLE banking_consents
    DROP COLUMN IF EXISTS provider_connector_id;
ALTER TABLE banking_consents
    DROP COLUMN IF EXISTS provider_item_id;
