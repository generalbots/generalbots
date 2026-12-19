DROP INDEX IF EXISTS xrm_pipeline_stages_pipeline_name;
ALTER TABLE xrm_pipeline_stages
    DROP CONSTRAINT IF EXISTS xrm_pipeline_stages_unique;
ALTER TABLE xrm_pipeline_stages
    ADD CONSTRAINT xrm_pipeline_stages_unique UNIQUE (org_id, bot_id, name);
