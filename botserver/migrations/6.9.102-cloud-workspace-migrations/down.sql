DROP TABLE IF EXISTS cloud_workspace_migration_events;
DROP FUNCTION IF EXISTS cloud_workspace_migration_event_append_only();
DROP TABLE IF EXISTS cloud_workspace_migration_checkpoints;
DROP TABLE IF EXISTS cloud_workspace_migration_manifests;
DROP FUNCTION IF EXISTS cloud_workspace_migration_manifest_immutable();
DROP TABLE IF EXISTS cloud_workspace_migrations;
