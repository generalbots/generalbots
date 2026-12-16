-- #4227 — public storefront seller profiles and server-side signup selection.
--
-- Additive only. A provider must explicitly opt in to the public directory and
-- provide its own public trading profile; a maintainer/editorial listing is
-- never a grant. Selection tokens are opaque, browser-flow-bound references
-- whose state lives here; no identity, price or authentication material is
-- stored in marketing URLs.

CREATE TABLE IF NOT EXISTS storefront_provider_profiles (
    provider_id UUID PRIMARY KEY REFERENCES saas_providers (id) ON DELETE CASCADE,
    installation_id UUID NOT NULL,
    opted_in BOOLEAN NOT NULL DEFAULT FALSE,
    trading_name VARCHAR(255) NOT NULL,
    supported_languages TEXT[] NOT NULL DEFAULT ARRAY['en']::text[],
    region VARCHAR(120) NOT NULL DEFAULT '',
    service_mode VARCHAR(32) NOT NULL DEFAULT 'managed',
    support_channel VARCHAR(255) NOT NULL DEFAULT '',
    seller_terms_url TEXT NOT NULL DEFAULT '',
    seller_terms_version VARCHAR(64) NOT NULL DEFAULT '',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT fk_storefront_profile_provider
        FOREIGN KEY (installation_id, provider_id)
        REFERENCES saas_providers (installation_id, id) ON DELETE CASCADE,
    CONSTRAINT ck_storefront_profile_service_mode
        CHECK (service_mode IN ('managed', 'self_service', 'assisted')),
    CONSTRAINT ck_storefront_profile_terms_url
        CHECK (seller_terms_url = '' OR seller_terms_url ~ '^https://')
);

CREATE INDEX IF NOT EXISTS idx_storefront_provider_profiles_opt_in
    ON storefront_provider_profiles (installation_id, opted_in, provider_id);

-- A provider may have multiple published offers per installation; keep a
-- clean public price basis (currency + billing period) on each offer.
ALTER TABLE saas_provider_offers
    ADD COLUMN IF NOT EXISTS billing_period VARCHAR(32) NOT NULL DEFAULT 'monthly';

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
         WHERE conname = 'ck_saas_provider_offer_billing_period'
    ) THEN
        ALTER TABLE saas_provider_offers
            ADD CONSTRAINT ck_saas_provider_offer_billing_period
            CHECK (billing_period IN ('monthly', 'yearly', 'one_time'));
    END IF;
END $$;

CREATE TABLE IF NOT EXISTS storefront_selections (
    id UUID PRIMARY KEY,
    installation_id UUID NOT NULL,
    provider_id UUID NOT NULL,
    provider_handle VARCHAR(120) NOT NULL,
    offer_id UUID,
    offer_handle VARCHAR(120),
    offer_revision BIGINT,
    locale VARCHAR(16) NOT NULL DEFAULT 'en',
    currency VARCHAR(3) NOT NULL DEFAULT '',
    term VARCHAR(32) NOT NULL DEFAULT 'monthly',
    price_basis VARCHAR(64) NOT NULL DEFAULT '',
    approved_destination TEXT NOT NULL,
    flow_hash TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    status VARCHAR(16) NOT NULL DEFAULT 'active',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL,
    consumed_at TIMESTAMPTZ,
    superseded_by UUID,
    CONSTRAINT ck_storefront_selection_status
        CHECK (status IN ('active', 'consumed', 'superseded', 'cleared')),
    CONSTRAINT ck_storefront_selection_term
        CHECK (term IN ('monthly', 'yearly', 'one_time')),
    CONSTRAINT ck_storefront_selection_provider_handle
        CHECK (provider_handle = lower(provider_handle)
            AND provider_handle ~ '^[a-z0-9](?:[a-z0-9-]{0,118}[a-z0-9])?$'),
    CONSTRAINT ck_storefront_selection_offer_handle
        CHECK (offer_handle IS NULL OR (offer_handle = lower(offer_handle)
            AND offer_handle ~ '^[a-z0-9](?:[a-z0-9-]{0,118}[a-z0-9])?$')),
    CONSTRAINT ck_storefront_selection_expiry
        CHECK (expires_at > created_at),
    CONSTRAINT ck_storefront_selection_hashes
        CHECK (length(token_hash) > 0 AND length(flow_hash) > 0),
    CONSTRAINT ck_storefront_selection_offer_pair
        CHECK ((offer_id IS NULL) = (offer_handle IS NULL)),
    CONSTRAINT ck_storefront_selection_offer_revision
        CHECK ((offer_handle IS NULL AND offer_revision IS NULL)
            OR (offer_handle IS NOT NULL AND offer_revision IS NOT NULL)),
    CONSTRAINT fk_storefront_selection_superseded
        FOREIGN KEY (superseded_by) REFERENCES storefront_selections (id) ON DELETE SET NULL,
    CONSTRAINT fk_storefront_selection_provider
        FOREIGN KEY (installation_id, provider_id)
        REFERENCES saas_providers (installation_id, id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_storefront_selections_provider
    ON storefront_selections (installation_id, provider_id, status);
CREATE INDEX IF NOT EXISTS idx_storefront_selections_expiry
    ON storefront_selections (expires_at)
    WHERE status = 'active';
