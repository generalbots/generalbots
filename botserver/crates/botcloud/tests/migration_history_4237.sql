-- Run with psql -X -f against an empty disposable PostgreSQL database.
\set ON_ERROR_STOP on
BEGIN;
CREATE SCHEMA test_migration_history_4237;
SET LOCAL search_path = test_migration_history_4237, pg_catalog;
CREATE TABLE cloud_workspaces (id UUID PRIMARY KEY);
\ir ../../../migrations/6.9.102-cloud-workspace-migrations/up.sql
\ir ../../../migrations/7.0.9-cloud-migration-history/up.sql
\ir ../../../migrations/7.0.9-cloud-migration-history/down.sql
\ir ../../../migrations/7.0.9-cloud-migration-history/up.sql

DO $$
DECLARE
    workspace UUID := gen_random_uuid();
    job UUID := gen_random_uuid();
BEGIN
    INSERT INTO cloud_workspaces VALUES (workspace);
    INSERT INTO cloud_workspace_migrations
        (id, org_id, branch_id, workspace_id, plan_revision, payload)
        VALUES (job, gen_random_uuid(), gen_random_uuid(), workspace, 'v1', '{}');
    INSERT INTO cloud_workspace_migration_manifests (job_id, sha256, manifest)
        VALUES (job, 'fixture', '{}');
    INSERT INTO cloud_workspace_migration_events (id, job_id, actor_id, action, payload)
        VALUES (gen_random_uuid(), job, gen_random_uuid(), 'rehearsed', '{}');

    BEGIN
        DELETE FROM cloud_workspace_migration_events WHERE job_id = job;
        RAISE EXCEPTION 'Audit history could be removed';
    EXCEPTION WHEN check_violation THEN NULL;
    END;
    BEGIN
        DELETE FROM cloud_workspace_migration_manifests WHERE job_id = job;
        RAISE EXCEPTION 'Manifest could be removed';
    EXCEPTION WHEN check_violation THEN NULL;
    END;

    DELETE FROM cloud_workspaces WHERE id = workspace;
    IF EXISTS (SELECT FROM cloud_workspace_migration_events WHERE job_id = job)
        OR EXISTS (SELECT FROM cloud_workspace_migration_manifests WHERE job_id = job)
        OR EXISTS (SELECT FROM cloud_workspace_migrations WHERE id = job) THEN
        RAISE EXCEPTION 'Workspace retention cascade left orphaned records';
    END IF;
END $$;
ROLLBACK;
