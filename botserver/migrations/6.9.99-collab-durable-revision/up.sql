-- One durable revision per collaborative resource (#3716).
--
-- Every accepted operation took its Lamport stamp from a plain read of
-- `collab_resource_state`, and no transaction serialised writers of the same
-- resource. Two replicas could read the same `current_version`, stamp two
-- different operations with the same number, and whichever `upsert_state`
-- committed last could move `current_version` backwards. A reconnecting client
-- that used the shared number as its cursor silently skipped the sibling
-- operation, so the history it replayed was not the history the server had
-- accepted. The writers are now serialised on a per-resource advisory lock
-- inside the insert transaction (see `collab_ops::read_current_version`).
--
-- `client_op_id` makes a retried submission idempotent: a rolling restart can
-- lose the HTTP response but not the committed row, and the retry must return
-- the recorded outcome instead of appending a second operation. The partial
-- unique index is the storage backstop for that contract; it ignores legacy
-- rows, which all carry the empty default.
ALTER TABLE collab_ops
    ADD COLUMN IF NOT EXISTS client_op_id VARCHAR(128) NOT NULL DEFAULT '';

CREATE UNIQUE INDEX IF NOT EXISTS uq_collab_ops_client_op
    ON collab_ops (resource_type, resource_id, actor_id, client_op_id)
    WHERE client_op_id <> '';

-- Replay reads `lamport_ts > since` ordered by `lamport_ts`. `id` is the tie
-- break so a page stays stable for rows written before the serialised writer,
-- which may share a stamp.
CREATE INDEX IF NOT EXISTS idx_collab_ops_replay
    ON collab_ops (resource_type, resource_id, lamport_ts, id);
