DROP TABLE IF EXISTS meet_thread_follows;
DROP TABLE IF EXISTS meet_conversation_reads;

DROP INDEX IF EXISTS idx_meet_conversations_scope;
ALTER TABLE meet_conversations
    DROP COLUMN IF EXISTS org_id,
    DROP COLUMN IF EXISTS branch_id;

DROP INDEX IF EXISTS idx_meet_conv_messages_idempotency;
DROP INDEX IF EXISTS idx_meet_conv_messages_thread;
ALTER TABLE meet_conversation_messages
    DROP COLUMN IF EXISTS deleted_by,
    DROP COLUMN IF EXISTS deleted_at,
    DROP COLUMN IF EXISTS is_deleted,
    DROP COLUMN IF EXISTS client_message_id,
    DROP COLUMN IF EXISTS mentions,
    DROP COLUMN IF EXISTS thread_root_id;

DROP TABLE IF EXISTS meet_mentions;
