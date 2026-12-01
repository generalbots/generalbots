DROP INDEX IF EXISTS idx_migration_imports_scope_created;
DROP INDEX IF EXISTS idx_migration_import_items_run;
DROP INDEX IF EXISTS idx_migration_import_items_applied;
DROP TABLE IF EXISTS migration_import_items;
DROP TABLE IF EXISTS migration_imports;