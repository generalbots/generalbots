-- #3328 — XRM becomes the extended relationship app: a category taxonomy with
-- a per-category default pipeline, content entities, programmes/applications,
-- Intel tables and a versioned business plan. Everything is tenant-scoped by
-- `org_id`/`branch_id`; the category/pipeline catalog rows are global and use
-- the nil UUID so every branch can read them.

-- ---------------------------------------------------------------------------
-- 1. Categories + pipelines (catalog, branch_id = nil for the catalogue)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_categories (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    slug VARCHAR(40) NOT NULL UNIQUE,
    label VARCHAR(120) NOT NULL,
    parent_id UUID REFERENCES xrm_categories(id) ON DELETE SET NULL,
    color VARCHAR(20),
    icon VARCHAR(50),
    sort_order INT NOT NULL DEFAULT 0,
    applies_to VARCHAR(20) NOT NULL DEFAULT 'account',
    field_schema JSONB NOT NULL DEFAULT '{"fields":[]}'::jsonb,
    default_pipeline_id UUID,
    is_active BOOLEAN NOT NULL DEFAULT true,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS xrm_pipelines (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    category_slug VARCHAR(40) NOT NULL,
    name VARCHAR(120) NOT NULL,
    entity_type VARCHAR(20) NOT NULL DEFAULT 'account',
    is_default BOOLEAN NOT NULL DEFAULT false,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS xrm_pipelines_cat_branch_name
    ON xrm_pipelines (category_slug, branch_id, name);
CREATE UNIQUE INDEX IF NOT EXISTS xrm_pipelines_default_per_category
    ON xrm_pipelines (category_slug, branch_id) WHERE is_default;

-- Existing live table had no pipeline link. All additions are nullable or
-- defaulted so the old global pipeline rows (`pipeline_id IS NULL`) stay valid.
ALTER TABLE xrm_pipeline_stages
    ADD COLUMN IF NOT EXISTS pipeline_id UUID REFERENCES xrm_pipelines(id) ON DELETE CASCADE;
ALTER TABLE xrm_pipeline_stages ADD COLUMN IF NOT EXISTS key VARCHAR(60);
ALTER TABLE xrm_pipeline_stages ADD COLUMN IF NOT EXISTS label VARCHAR(120);
ALTER TABLE xrm_pipeline_stages ADD COLUMN IF NOT EXISTS required_fields JSONB NOT NULL DEFAULT '[]'::jsonb;
ALTER TABLE xrm_pipeline_stages ADD COLUMN IF NOT EXISTS sla_days INT;
ALTER TABLE xrm_pipeline_stages ADD COLUMN IF NOT EXISTS metadata JSONB NOT NULL DEFAULT '{}'::jsonb;

CREATE INDEX IF NOT EXISTS idx_xrm_pipeline_stages_pipeline
    ON xrm_pipeline_stages (pipeline_id, stage_order);

-- The legacy `UNIQUE (org_id, bot_id, name)` forbade the same phase name
-- (e.g. "intro") in two category pipelines owned by one bot. Scope the
-- uniqueness to the pipeline instead; legacy rows with NULL pipeline_id keep
-- their old name uniqueness.
-- Drop any unique constraint that still covers exactly (org_id, bot_id, name),
-- whatever its name, so the per-pipeline uniqueness below can be installed.
DO $$
DECLARE con record;
BEGIN
    FOR con IN
        SELECT c.conname
        FROM pg_constraint c
        WHERE c.conrelid = 'xrm_pipeline_stages'::regclass
          AND c.contype = 'u'
          AND (
              SELECT array_agg(a.attname::text ORDER BY a.attname::text)
              FROM pg_attribute a
              WHERE a.attrelid = c.conrelid AND a.attnum = ANY (c.conkey)
            ) = ARRAY['bot_id', 'name', 'org_id']::text[]
    LOOP
        EXECUTE format('ALTER TABLE xrm_pipeline_stages DROP CONSTRAINT %I', con.conname);
    END LOOP;
END $$;

ALTER TABLE xrm_pipeline_stages DROP CONSTRAINT IF EXISTS xrm_pipeline_stages_unique;
ALTER TABLE xrm_pipeline_stages DROP CONSTRAINT IF EXISTS xrm_pipeline_stages_org_id_bot_id_name_key;
CREATE UNIQUE INDEX IF NOT EXISTS xrm_pipeline_stages_pipeline_name
    ON xrm_pipeline_stages (org_id, bot_id, COALESCE(pipeline_id, '00000000-0000-0000-0000-000000000000'::uuid), name);



-- ---------------------------------------------------------------------------
-- 2. Category on the account/contact/lead/opportunity row
-- ---------------------------------------------------------------------------
ALTER TABLE xrm_accounts ADD COLUMN IF NOT EXISTS category_slug VARCHAR(40);
ALTER TABLE xrm_contacts ADD COLUMN IF NOT EXISTS category_slug VARCHAR(40);
ALTER TABLE xrm_leads ADD COLUMN IF NOT EXISTS category_slug VARCHAR(40);
ALTER TABLE xrm_deals ADD COLUMN IF NOT EXISTS category_slug VARCHAR(40);

CREATE INDEX IF NOT EXISTS idx_xrm_accounts_category ON xrm_accounts (branch_id, category_slug);
CREATE INDEX IF NOT EXISTS idx_xrm_contacts_category ON xrm_contacts (branch_id, category_slug);
CREATE INDEX IF NOT EXISTS idx_xrm_deals_category ON xrm_deals (branch_id, category_slug);

-- Backfill from the legacy `kind` / `contact_type` custom-field values.
UPDATE xrm_accounts SET category_slug = CASE
    lower(coalesce(custom_fields->>'legacy_kind', custom_fields->>'legacy_contact_type', ''))
    WHEN 'fund' THEN 'investor_fund'
    WHEN 'capital' THEN 'investor_fund'
    WHEN 'investor' THEN 'investor_fund'
    WHEN 'angel' THEN 'investor_angel'
    WHEN 'angel_network' THEN 'investor_angel'
    WHEN 'accelerator' THEN 'accelerator'
    WHEN 'startup-program' THEN 'accelerator'
    WHEN 'partner' THEN 'partner'
    WHEN 'channel' THEN 'partner'
    WHEN 'customer' THEN 'customer'
    WHEN 'media' THEN 'media'
    WHEN 'press' THEN 'media'
    WHEN 'programme' THEN 'program'
    WHEN 'gov_program' THEN 'program'
    WHEN 'grant_program' THEN 'program'
    WHEN 'credits_program' THEN 'program'
    WHEN 'open-source-program' THEN 'program'
    WHEN 'app_store' THEN 'platform'
    WHEN 'review_site' THEN 'platform'
    WHEN 'software_directory' THEN 'platform'
    WHEN 'package_manager' THEN 'platform'
    WHEN 'marketplace' THEN 'platform'
    WHEN 'vendor' THEN 'vendor'
    WHEN 'supplier' THEN 'vendor'
    WHEN 'lead' THEN 'lead'
    ELSE 'other'
END
WHERE category_slug IS NULL
  AND coalesce(custom_fields->>'legacy_kind', custom_fields->>'legacy_contact_type') IS NOT NULL;

UPDATE xrm_contacts SET category_slug = CASE
    lower(coalesce(custom_fields->>'legacy_contact_type', custom_fields->>'legacy_kind', ''))
    WHEN 'fund' THEN 'investor_fund'
    WHEN 'capital' THEN 'investor_fund'
    WHEN 'investor' THEN 'investor_fund'
    WHEN 'angel' THEN 'investor_angel'
    WHEN 'angel_network' THEN 'investor_angel'
    WHEN 'accelerator' THEN 'accelerator'
    WHEN 'startup-program' THEN 'accelerator'
    WHEN 'partner' THEN 'partner'
    WHEN 'channel' THEN 'partner'
    WHEN 'customer' THEN 'customer'
    WHEN 'media' THEN 'media'
    WHEN 'press' THEN 'media'
    WHEN 'programme' THEN 'program'
    WHEN 'gov_program' THEN 'program'
    WHEN 'grant_program' THEN 'program'
    WHEN 'credits_program' THEN 'program'
    WHEN 'open-source-program' THEN 'program'
    WHEN 'app_store' THEN 'platform'
    WHEN 'review_site' THEN 'platform'
    WHEN 'software_directory' THEN 'platform'
    WHEN 'package_manager' THEN 'platform'
    WHEN 'marketplace' THEN 'platform'
    WHEN 'vendor' THEN 'vendor'
    WHEN 'supplier' THEN 'vendor'
    WHEN 'lead' THEN 'lead'
    ELSE 'other'
END
WHERE category_slug IS NULL
  AND coalesce(custom_fields->>'legacy_contact_type', custom_fields->>'legacy_kind') IS NOT NULL;

UPDATE xrm_deals SET category_slug = CASE
    lower(coalesce(custom_fields->>'legacy_kind', custom_fields->>'legacy_contact_type', ''))
    WHEN 'fund' THEN 'investor_fund'
    WHEN 'capital' THEN 'investor_fund'
    WHEN 'angel' THEN 'investor_angel'
    WHEN 'angel_network' THEN 'investor_angel'
    WHEN 'accelerator' THEN 'accelerator'
    WHEN 'partner' THEN 'partner'
    WHEN 'channel' THEN 'partner'
    WHEN 'customer' THEN 'customer'
    WHEN 'media' THEN 'media'
    WHEN 'press' THEN 'media'
    WHEN 'programme' THEN 'program'
    WHEN 'grant_program' THEN 'program'
    WHEN 'vendor' THEN 'vendor'
    WHEN 'supplier' THEN 'vendor'
    WHEN 'lead' THEN 'lead'
    ELSE 'other'
END
WHERE category_slug IS NULL
  AND coalesce(custom_fields->>'legacy_kind', custom_fields->>'legacy_contact_type') IS NOT NULL;

UPDATE xrm_leads SET category_slug = CASE
    lower(coalesce(custom_fields->>'legacy_kind', custom_fields->>'legacy_contact_type', ''))
    WHEN 'fund' THEN 'investor_fund'
    WHEN 'angel' THEN 'investor_angel'
    WHEN 'accelerator' THEN 'accelerator'
    WHEN 'partner' THEN 'partner'
    WHEN 'customer' THEN 'customer'
    WHEN 'media' THEN 'media'
    WHEN 'programme' THEN 'program'
    WHEN 'vendor' THEN 'vendor'
    WHEN 'lead' THEN 'lead'
    ELSE 'other'
END
WHERE category_slug IS NULL
  AND coalesce(custom_fields->>'legacy_kind', custom_fields->>'legacy_contact_type') IS NOT NULL;

-- ---------------------------------------------------------------------------
-- 3. Seed the 11 categories exactly (idempotent by slug)
-- ---------------------------------------------------------------------------
INSERT INTO xrm_categories (slug, label, color, icon, sort_order, applies_to, field_schema) VALUES
('investor_fund', 'Fund / VC', '#2563eb', 'bank', 10, 'account', '{"fields":[
    {"key":"cheque_min","label":"Cheque min","type":"number"},
    {"key":"cheque_max","label":"Cheque max","type":"number"},
    {"key":"stage_focus","label":"Stage focus","type":"text"},
    {"key":"sector_focus","label":"Sector focus","type":"text"},
    {"key":"thesis","label":"Thesis","type":"text"},
    {"key":"fund_size","label":"Fund size","type":"number"},
    {"key":"portfolio","label":"Portfolio","type":"text"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('investor_angel', 'Angel / network', '#7c3aed', 'sparkles', 20, 'contact', '{"fields":[
    {"key":"ticket_min","label":"Ticket min","type":"number"},
    {"key":"ticket_max","label":"Ticket max","type":"number"},
    {"key":"sectors","label":"Sectors","type":"text"},
    {"key":"co_invest","label":"Co-invest","type":"text"},
    {"key":"intro_path","label":"Intro path","type":"text"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('accelerator', 'Accelerator / incubator', '#0891b2', 'rocket', 30, 'account', '{"fields":[
    {"key":"cohort","label":"Cohort","type":"text"},
    {"key":"deadline","label":"Deadline","type":"date"},
    {"key":"equity","label":"Equity","type":"number"},
    {"key":"stipend","label":"Stipend","type":"number"},
    {"key":"demo_day","label":"Demo day","type":"date"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('partner', 'Partner / channel', '#059669', 'handshake', 40, 'account', '{"fields":[
    {"key":"partnership_type","label":"Partnership type","type":"text"},
    {"key":"territory","label":"Territory","type":"text"},
    {"key":"agreement_url","label":"Agreement URL","type":"url"},
    {"key":"commission","label":"Commission","type":"number"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('customer', 'Customer', '#16a34a', 'user-check', 50, 'account', '{"fields":[
    {"key":"plan","label":"Plan","type":"text"},
    {"key":"arr","label":"ARR","type":"number"},
    {"key":"renewal","label":"Renewal","type":"date"},
    {"key":"invoice_email","label":"Invoice e-mail","type":"text"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('media', 'Media / press', '#db2777', 'newspaper', 60, 'contact', '{"fields":[
    {"key":"outlet","label":"Outlet","type":"text"},
    {"key":"beat","label":"Beat","type":"text"},
    {"key":"audience","label":"Audience","type":"text"},
    {"key":"deadline","label":"Deadline","type":"date"},
    {"key":"embargo","label":"Embargo","type":"boolean"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('program', 'Program / grant', '#d97706', 'award', 70, 'account', '{"fields":[
    {"key":"eligibility","label":"Eligibility","type":"text"},
    {"key":"deadline","label":"Deadline","type":"date"},
    {"key":"application_url","label":"Application URL","type":"url"},
    {"key":"award","label":"Award","type":"number"},
    {"key":"cohort","label":"Cohort","type":"text"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('platform', 'Platform / directory', '#4f46e5', 'layout-grid', 80, 'account', '{"fields":[
    {"key":"listing_url","label":"Listing URL","type":"url"},
    {"key":"scrape_mode","label":"Scrape mode","type":"text"},
    {"key":"automation_status","label":"Automation status","type":"text"},
    {"key":"investors_found","label":"Investors found","type":"number"},
    {"key":"renewal","label":"Renewal","type":"date"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('lead', 'Lead', '#64748b', 'target', 90, 'contact', '{"fields":[
    {"key":"source","label":"Source","type":"text"},
    {"key":"score","label":"Score","type":"number"},
    {"key":"owner","label":"Owner","type":"text"},
    {"key":"stage","label":"Stage","type":"text"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('vendor', 'Vendor / supplier', '#b45309', 'truck', 100, 'account', '{"fields":[
    {"key":"contract_url","label":"Contract URL","type":"url"},
    {"key":"category","label":"Category","type":"text"},
    {"key":"renewal","label":"Renewal","type":"date"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb),
('other', 'Other', '#52525b', 'circle-dot', 110, 'account', '{"fields":[
    {"key":"free_notes","label":"Notes","type":"text"},
    {"key":"do_not_contact","label":"Do not contact","type":"boolean"},
    {"key":"legacy_source","label":"Legacy source","type":"text"}]}'::jsonb)
ON CONFLICT (slug) DO NOTHING;

-- One global default pipeline per category. Phase rows are seeded per branch
-- by `botxrm::pipelines::seed_category_pipelines` at bootstrap (stages carry
-- NOT NULL bot_id), so the catalog itself stays tenant-free.
INSERT INTO xrm_pipelines (category_slug, name, entity_type, is_default) VALUES
    ('investor_fund', 'Investor — Fund/VC', 'account', true),
    ('investor_angel', 'Investor — Angel', 'contact', true),
    ('accelerator', 'Accelerator', 'account', true),
    ('partner', 'Partner', 'account', true),
    ('customer', 'Customer', 'account', true),
    ('media', 'Media', 'contact', true),
    ('program', 'Program / grant', 'account', true),
    ('platform', 'Platform / directory', 'account', true),
    ('lead', 'Lead', 'contact', true),
    ('vendor', 'Vendor', 'account', true),
    ('other', 'Other', 'account', true)
ON CONFLICT (category_slug, branch_id, name) DO NOTHING;

UPDATE xrm_categories c
SET default_pipeline_id = p.id
FROM xrm_pipelines p
WHERE p.category_slug = c.slug
  AND p.is_default
  AND p.branch_id = '00000000-0000-0000-0000-000000000000'::uuid
  AND c.default_pipeline_id IS NULL;

-- ---------------------------------------------------------------------------
-- 4. Content entities
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_ideas (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    legacy_id TEXT,
    owner_id UUID,
    title VARCHAR(500) NOT NULL,
    body TEXT,
    stage VARCHAR(40) NOT NULL DEFAULT 'new',
    score INT NOT NULL DEFAULT 0,
    account_id UUID,
    contact_id UUID,
    source VARCHAR(100),
    status VARCHAR(40) NOT NULL DEFAULT 'active',
    tags TEXT[],
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_ideas_branch ON xrm_ideas (branch_id, created_at DESC);

CREATE TABLE IF NOT EXISTS xrm_content (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    legacy_id TEXT,
    owner_id UUID,
    title VARCHAR(500) NOT NULL,
    kind VARCHAR(20) NOT NULL DEFAULT 'article',
    body TEXT,
    url TEXT,
    published_at TIMESTAMPTZ,
    account_id UUID,
    status VARCHAR(40) NOT NULL DEFAULT 'draft',
    tags TEXT[],
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_content_branch ON xrm_content (branch_id, created_at DESC);

CREATE TABLE IF NOT EXISTS xrm_comments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    legacy_id TEXT,
    target_type VARCHAR(40) NOT NULL,
    target_id UUID NOT NULL,
    author_id UUID,
    body TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_comments_target ON xrm_comments (branch_id, target_type, target_id);

CREATE TABLE IF NOT EXISTS xrm_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    from_type VARCHAR(40) NOT NULL,
    from_id UUID NOT NULL,
    to_type VARCHAR(40) NOT NULL,
    to_id UUID NOT NULL,
    relation VARCHAR(60) NOT NULL DEFAULT 'related',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_links_from ON xrm_links (branch_id, from_type, from_id);

CREATE TABLE IF NOT EXISTS xrm_tags (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    slug VARCHAR(80) NOT NULL,
    label VARCHAR(120) NOT NULL,
    color VARCHAR(20),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS xrm_tags_branch_slug ON xrm_tags (branch_id, slug);

CREATE TABLE IF NOT EXISTS xrm_tag_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    tag_id UUID NOT NULL REFERENCES xrm_tags(id) ON DELETE CASCADE,
    target_type VARCHAR(40) NOT NULL,
    target_id UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS xrm_tag_links_once
    ON xrm_tag_links (tag_id, target_type, target_id);

CREATE TABLE IF NOT EXISTS xrm_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    legacy_id TEXT,
    target_type VARCHAR(40) NOT NULL,
    target_id UUID NOT NULL,
    kind VARCHAR(60) NOT NULL DEFAULT 'note',
    body TEXT,
    occurred_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    actor_id UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_events_target ON xrm_events (branch_id, target_type, target_id, occurred_at DESC);

-- ---------------------------------------------------------------------------
-- 5. Programmes / applications
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_programmes (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    slug VARCHAR(120) NOT NULL,
    name VARCHAR(255) NOT NULL,
    funder VARCHAR(255),
    url TEXT,
    lane VARCHAR(60),
    form_vendor VARCHAR(60),
    criteria TEXT,
    status VARCHAR(40) NOT NULL DEFAULT 'open',
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS xrm_programmes_branch_slug ON xrm_programmes (branch_id, slug);

CREATE TABLE IF NOT EXISTS xrm_programme_fields (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    programme_id UUID NOT NULL REFERENCES xrm_programmes(id) ON DELETE CASCADE,
    key VARCHAR(120) NOT NULL,
    label VARCHAR(255) NOT NULL,
    field_type VARCHAR(40) NOT NULL DEFAULT 'text',
    required BOOLEAN NOT NULL DEFAULT false,
    options JSONB NOT NULL DEFAULT '[]'::jsonb,
    sort_order INT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE UNIQUE INDEX IF NOT EXISTS xrm_programme_fields_once ON xrm_programme_fields (programme_id, key);

CREATE TABLE IF NOT EXISTS xrm_applications (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    programme_id UUID NOT NULL REFERENCES xrm_programmes(id) ON DELETE CASCADE,
    account_id UUID,
    contact_id UUID,
    status VARCHAR(40) NOT NULL DEFAULT 'draft',
    answers JSONB NOT NULL DEFAULT '{}'::jsonb,
    deadline DATE,
    submitted_at TIMESTAMPTZ,
    score INT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_applications_programme ON xrm_applications (programme_id, status);

-- ---------------------------------------------------------------------------
-- 6. Intel
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS xrm_competitors (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    name VARCHAR(255) NOT NULL,
    url TEXT,
    description TEXT,
    strengths TEXT,
    weaknesses TEXT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_competitors_branch ON xrm_competitors (branch_id, name);

CREATE TABLE IF NOT EXISTS xrm_keywords (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    term VARCHAR(255) NOT NULL,
    intent VARCHAR(60),
    volume INT,
    difficulty INT,
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_keywords_branch ON xrm_keywords (branch_id, term);

CREATE TABLE IF NOT EXISTS xrm_tools (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    name VARCHAR(255) NOT NULL,
    url TEXT,
    category VARCHAR(120),
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_tools_branch ON xrm_tools (branch_id, name);

CREATE TABLE IF NOT EXISTS xrm_intel_sources (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    name VARCHAR(255) NOT NULL,
    url TEXT,
    kind VARCHAR(60),
    cadence VARCHAR(60),
    notes TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_intel_sources_branch ON xrm_intel_sources (branch_id, name);

CREATE TABLE IF NOT EXISTS xrm_signals (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    source_id UUID REFERENCES xrm_intel_sources(id) ON DELETE SET NULL,
    kind VARCHAR(60),
    title VARCHAR(500) NOT NULL,
    summary TEXT,
    url TEXT,
    observed_at TIMESTAMPTZ,
    score INT,
    metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_signals_branch ON xrm_signals (branch_id, observed_at DESC);

CREATE TABLE IF NOT EXISTS xrm_intel_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    from_type VARCHAR(40) NOT NULL,
    from_id UUID NOT NULL,
    to_type VARCHAR(40) NOT NULL,
    to_id UUID NOT NULL,
    relation VARCHAR(60) NOT NULL DEFAULT 'related',
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_xrm_intel_links_from ON xrm_intel_links (branch_id, from_type, from_id);

-- ---------------------------------------------------------------------------
-- 7. Business plan (versioned, lives inside Goals)
-- ---------------------------------------------------------------------------
CREATE TABLE IF NOT EXISTS business_plans (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000'::uuid,
    legacy_id TEXT,
    version INT NOT NULL DEFAULT 1,
    language VARCHAR(10) NOT NULL DEFAULT 'en',
    title VARCHAR(255) NOT NULL,
    body TEXT NOT NULL DEFAULT '',
    is_current BOOLEAN NOT NULL DEFAULT false,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- At most one current plan per org + language.
CREATE UNIQUE INDEX IF NOT EXISTS business_plans_current_lang
    ON business_plans (org_id, language) WHERE is_current;
CREATE INDEX IF NOT EXISTS idx_business_plans_branch ON business_plans (branch_id, language, version DESC);
