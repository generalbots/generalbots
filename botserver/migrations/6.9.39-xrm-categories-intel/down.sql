-- #3328 — reverse the XRM categories / content / programmes / Intel migration.
DROP INDEX IF EXISTS idx_business_plans_branch;
DROP INDEX IF EXISTS business_plans_current_lang;
DROP TABLE IF EXISTS business_plans;

DROP INDEX IF EXISTS idx_xrm_intel_links_from;
DROP TABLE IF EXISTS xrm_intel_links;
DROP INDEX IF EXISTS idx_xrm_signals_branch;
DROP TABLE IF EXISTS xrm_signals;
DROP INDEX IF EXISTS idx_xrm_intel_sources_branch;
DROP TABLE IF EXISTS xrm_intel_sources;
DROP INDEX IF EXISTS idx_xrm_tools_branch;
DROP TABLE IF EXISTS xrm_tools;
DROP INDEX IF EXISTS idx_xrm_keywords_branch;
DROP TABLE IF EXISTS xrm_keywords;
DROP INDEX IF EXISTS idx_xrm_competitors_branch;
DROP TABLE IF EXISTS xrm_competitors;

DROP INDEX IF EXISTS idx_xrm_applications_programme;
DROP TABLE IF EXISTS xrm_applications;
DROP INDEX IF EXISTS xrm_programme_fields_once;
DROP TABLE IF EXISTS xrm_programme_fields;
DROP INDEX IF EXISTS xrm_programmes_branch_slug;
DROP TABLE IF EXISTS xrm_programmes;

DROP INDEX IF EXISTS idx_xrm_events_target;
DROP TABLE IF EXISTS xrm_events;
DROP INDEX IF EXISTS xrm_tag_links_once;
DROP TABLE IF EXISTS xrm_tag_links;
DROP INDEX IF EXISTS xrm_tags_branch_slug;
DROP TABLE IF EXISTS xrm_tags;
DROP INDEX IF EXISTS idx_xrm_links_from;
DROP TABLE IF EXISTS xrm_links;
DROP INDEX IF EXISTS idx_xrm_comments_target;
DROP TABLE IF EXISTS xrm_comments;
DROP INDEX IF EXISTS idx_xrm_content_branch;
DROP TABLE IF EXISTS xrm_content;
DROP INDEX IF EXISTS idx_xrm_ideas_branch;
DROP TABLE IF EXISTS xrm_ideas;

UPDATE xrm_categories SET default_pipeline_id = NULL;
DROP INDEX IF EXISTS idx_xrm_deals_category;
DROP INDEX IF EXISTS idx_xrm_contacts_category;
DROP INDEX IF EXISTS idx_xrm_accounts_category;
ALTER TABLE IF EXISTS xrm_deals DROP COLUMN IF EXISTS category_slug;
ALTER TABLE IF EXISTS xrm_leads DROP COLUMN IF EXISTS category_slug;
ALTER TABLE IF EXISTS xrm_contacts DROP COLUMN IF EXISTS category_slug;
ALTER TABLE IF EXISTS xrm_accounts DROP COLUMN IF EXISTS category_slug;

DROP INDEX IF EXISTS xrm_pipeline_stages_pipeline_name;
DO $$ BEGIN
    ALTER TABLE xrm_pipeline_stages
        ADD CONSTRAINT xrm_pipeline_stages_unique UNIQUE (org_id, bot_id, name);
EXCEPTION
    WHEN duplicate_object THEN NULL;
    WHEN unique_violation THEN NULL;
END $$;
DROP INDEX IF EXISTS idx_xrm_pipeline_stages_pipeline;
ALTER TABLE IF EXISTS xrm_pipeline_stages DROP COLUMN IF EXISTS metadata;
ALTER TABLE IF EXISTS xrm_pipeline_stages DROP COLUMN IF EXISTS sla_days;
ALTER TABLE IF EXISTS xrm_pipeline_stages DROP COLUMN IF EXISTS required_fields;
ALTER TABLE IF EXISTS xrm_pipeline_stages DROP COLUMN IF EXISTS label;
ALTER TABLE IF EXISTS xrm_pipeline_stages DROP COLUMN IF EXISTS key;
ALTER TABLE IF EXISTS xrm_pipeline_stages DROP COLUMN IF EXISTS pipeline_id;

DROP INDEX IF EXISTS xrm_pipelines_default_per_category;
DROP INDEX IF EXISTS xrm_pipelines_cat_branch_name;
DROP TABLE IF EXISTS xrm_pipelines;
DROP TABLE IF EXISTS xrm_categories;
