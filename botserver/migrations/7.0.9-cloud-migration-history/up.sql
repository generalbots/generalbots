-- #4237. Preserve the original UPDATE guards and the workspace retention
-- cascade. PostgreSQL removes the parent before issuing the FK child deletes.
CREATE OR REPLACE FUNCTION cloud_workspace_migration_protect_history()
RETURNS TRIGGER AS $$
BEGIN
    IF EXISTS (SELECT 1 FROM cloud_workspace_migrations WHERE id = OLD.job_id) THEN
        RAISE EXCEPTION 'Migration history cannot be deleted while its job exists'
            USING ERRCODE = '23514';
    END IF;
    RETURN OLD;
END;
$$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS trg_cloud_migration_event_delete ON cloud_workspace_migration_events;
CREATE TRIGGER trg_cloud_migration_event_delete
    BEFORE DELETE ON cloud_workspace_migration_events
    FOR EACH ROW EXECUTE FUNCTION cloud_workspace_migration_protect_history();

DROP TRIGGER IF EXISTS trg_cloud_migration_manifest_delete ON cloud_workspace_migration_manifests;
CREATE TRIGGER trg_cloud_migration_manifest_delete
    BEFORE DELETE ON cloud_workspace_migration_manifests
    FOR EACH ROW EXECUTE FUNCTION cloud_workspace_migration_protect_history();
