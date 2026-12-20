-- #4617 hyperscale cell architecture: additive cell directory, tenant
-- assignments, revocation epochs, partitioned cell event outbox and sharded
-- placement metadata. Existing single-machine tables and default 'local' cell
-- behavior remain unchanged.

CREATE TABLE IF NOT EXISTS scale_cells (
    cell_id TEXT PRIMARY KEY,
    region_id TEXT NOT NULL,
    name TEXT NOT NULL,
    state TEXT NOT NULL DEFAULT 'active',
    endpoint TEXT NOT NULL,
    software_version TEXT NOT NULL DEFAULT '',
    postgres_authority TEXT NOT NULL,
    redis_namespace TEXT NOT NULL,
    object_storage_prefix TEXT NOT NULL,
    event_partition_count INTEGER NOT NULL DEFAULT 32,
    placement_shard_count INTEGER NOT NULL DEFAULT 16,
    connection_nodes INTEGER NOT NULL DEFAULT 1,
    max_connections_per_node BIGINT NOT NULL DEFAULT 100000,
    max_concurrent_operations_per_node BIGINT NOT NULL DEFAULT 20000,
    max_vms_per_host INTEGER NOT NULL DEFAULT 128,
    reserved_headroom_percent INTEGER NOT NULL DEFAULT 20,
    drain BOOLEAN NOT NULL DEFAULT FALSE,
    last_heartbeat_ms BIGINT NOT NULL DEFAULT 0,
    created_at_ms BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_scale_cells_region ON scale_cells(region_id, state);

CREATE TABLE IF NOT EXISTS scale_cell_tenant_assignments (
    tenant_id TEXT PRIMARY KEY,
    cell_id TEXT NOT NULL REFERENCES scale_cells(cell_id) ON DELETE RESTRICT,
    region_id TEXT NOT NULL,
    generation BIGINT NOT NULL DEFAULT 1,
    state TEXT NOT NULL DEFAULT 'active',
    source_cell_id TEXT,
    assigned_at_ms BIGINT NOT NULL DEFAULT 0,
    updated_at_ms BIGINT NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_scale_cell_assignments_cell
    ON scale_cell_tenant_assignments(cell_id, state);

CREATE TABLE IF NOT EXISTS scale_cell_revocation_epochs (
    cell_id TEXT PRIMARY KEY REFERENCES scale_cells(cell_id) ON DELETE CASCADE,
    epoch BIGINT NOT NULL DEFAULT 0,
    updated_at_ms BIGINT NOT NULL DEFAULT 0
);

ALTER TABLE scale_vm_placements
    ADD COLUMN IF NOT EXISTS cell_id TEXT NOT NULL DEFAULT 'local';
ALTER TABLE scale_vm_placements
    ADD COLUMN IF NOT EXISTS placement_shard INTEGER NOT NULL DEFAULT 0;
CREATE INDEX IF NOT EXISTS idx_scale_vm_placements_cell_shard
    ON scale_vm_placements(cell_id, placement_shard);

CREATE TABLE IF NOT EXISTS scale_partition_sequences (
    cell_id TEXT NOT NULL,
    partition_id INTEGER NOT NULL,
    tenant_id TEXT NOT NULL,
    stream_id TEXT NOT NULL,
    next_sequence BIGINT NOT NULL DEFAULT 1,
    PRIMARY KEY (cell_id, partition_id, tenant_id, stream_id)
);

CREATE TABLE IF NOT EXISTS scale_partitioned_event_log (
    cell_id TEXT NOT NULL,
    partition_id INTEGER NOT NULL,
    event_id TEXT NOT NULL,
    event_type TEXT NOT NULL,
    schema_version INTEGER NOT NULL DEFAULT 1,
    tenant_id TEXT NOT NULL,
    stream_id TEXT NOT NULL,
    sequence BIGINT NOT NULL,
    occurred_at_ms BIGINT NOT NULL,
    causation_id TEXT,
    correlation_id TEXT,
    idempotency_key TEXT,
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    published_at TIMESTAMPTZ,
    attempts INTEGER NOT NULL DEFAULT 0,
    claim_owner TEXT,
    claim_expires_at TIMESTAMPTZ,
    next_attempt_at TIMESTAMPTZ,
    PRIMARY KEY (cell_id, partition_id, event_id),
    CONSTRAINT uq_partitioned_event_stream_seq
        UNIQUE (cell_id, partition_id, tenant_id, stream_id, sequence)
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_partitioned_event_idempotency
    ON scale_partitioned_event_log
    (cell_id, partition_id, tenant_id, stream_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_partitioned_event_claim
    ON scale_partitioned_event_log
    (cell_id, partition_id, published_at, next_attempt_at);
