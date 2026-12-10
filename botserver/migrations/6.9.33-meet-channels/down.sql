-- Reverse #3148. Messages and calls keep their room; only the channel id and
-- channel tables are removed.
DROP INDEX IF EXISTS idx_meet_conv_calls_channel;
DROP INDEX IF EXISTS idx_meet_conv_messages_channel;

ALTER TABLE meet_conversation_calls DROP COLUMN IF EXISTS channel_id;
ALTER TABLE meet_conversation_messages DROP COLUMN IF EXISTS channel_id;

DO $$
BEGIN
    IF to_regclass('public.meet_call_spaces') IS NOT NULL THEN
        ALTER TABLE meet_call_spaces DROP COLUMN IF EXISTS channel_id;
    END IF;
END $$;

DROP TABLE IF EXISTS meet_channel_reads;
DROP TABLE IF EXISTS meet_channel_members;
DROP TABLE IF EXISTS meet_channels;
