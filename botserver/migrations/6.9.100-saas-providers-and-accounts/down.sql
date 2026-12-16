DROP TABLE IF EXISTS saas_reconciliation_quarantine;
DROP TABLE IF EXISTS saas_reconciliation_runs;
DROP TABLE IF EXISTS saas_legacy_owner_mappings;
DROP TABLE IF EXISTS saas_commercial_record_links;
DROP TABLE IF EXISTS saas_customer_service_bindings;
DROP TABLE IF EXISTS saas_customer_accounts;
DROP TABLE IF EXISTS saas_provider_offers;
DROP TABLE IF EXISTS saas_provider_grants;
DROP TABLE IF EXISTS saas_provider_domains;
ALTER TABLE saas_installations
    DROP CONSTRAINT IF EXISTS fk_saas_installations_default_provider;
DROP TABLE IF EXISTS saas_providers;
DROP TABLE IF EXISTS saas_installations;
DROP INDEX IF EXISTS uq_branches_org_id_id;
