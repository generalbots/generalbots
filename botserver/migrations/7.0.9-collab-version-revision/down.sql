DROP INDEX IF EXISTS idx_collab_versions_revision;
ALTER TABLE collab_versions DROP COLUMN IF EXISTS revision;
