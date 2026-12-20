DROP TABLE IF EXISTS scale_partitioned_event_log;
DROP TABLE IF EXISTS scale_partition_sequences;
DROP INDEX IF EXISTS idx_scale_vm_placements_cell_shard;
ALTER TABLE scale_vm_placements DROP COLUMN IF EXISTS placement_shard;
ALTER TABLE scale_vm_placements DROP COLUMN IF EXISTS cell_id;
DROP TABLE IF EXISTS scale_cell_revocation_epochs;
DROP TABLE IF EXISTS scale_cell_tenant_assignments;
DROP TABLE IF EXISTS scale_cells;
