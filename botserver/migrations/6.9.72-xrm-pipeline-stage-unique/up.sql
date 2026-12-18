-- #4404 — production databases that applied 6.9.39 before its constraint
-- cleanup still carry the legacy UNIQUE (org_id, bot_id, name) constraint
-- (named crm_pipeline_stages_unique after the table rename). That forbids the
-- same stage name (for example "proposal") in two pipelines owned by one bot,
-- including when POST /api/xrm/pipelines clones a pipeline. Remove any legacy
-- name-only uniqueness and install pipeline-scoped uniqueness idempotently.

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

ALTER TABLE xrm_pipeline_stages DROP CONSTRAINT IF EXISTS crm_pipeline_stages_unique;
ALTER TABLE xrm_pipeline_stages DROP CONSTRAINT IF EXISTS xrm_pipeline_stages_unique;
ALTER TABLE xrm_pipeline_stages DROP CONSTRAINT IF EXISTS xrm_pipeline_stages_org_id_bot_id_name_key;
DROP INDEX IF EXISTS crm_pipeline_stages_unique;
DROP INDEX IF EXISTS xrm_pipeline_stages_unique;

CREATE UNIQUE INDEX IF NOT EXISTS xrm_pipeline_stages_pipeline_name
    ON xrm_pipeline_stages (org_id, bot_id, COALESCE(pipeline_id, '00000000-0000-0000-0000-000000000000'::uuid), name);
