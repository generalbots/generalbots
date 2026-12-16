DROP INDEX IF EXISTS idx_collab_ops_replay;
DROP INDEX IF EXISTS uq_collab_ops_client_op;
ALTER TABLE collab_ops DROP COLUMN IF EXISTS client_op_id;
