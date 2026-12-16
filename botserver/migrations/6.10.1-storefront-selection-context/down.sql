DROP INDEX IF EXISTS idx_storefront_selections_expiry;
DROP INDEX IF EXISTS idx_storefront_selections_provider;
DROP TABLE IF EXISTS storefront_selections;
ALTER TABLE saas_provider_offers
    DROP CONSTRAINT IF EXISTS ck_saas_provider_offer_billing_period;
ALTER TABLE saas_provider_offers
    DROP COLUMN IF EXISTS billing_period;
DROP INDEX IF EXISTS idx_storefront_provider_profiles_opt_in;
DROP TABLE IF EXISTS storefront_provider_profiles;
