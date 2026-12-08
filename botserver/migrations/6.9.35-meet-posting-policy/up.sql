ALTER TABLE meet_conversations
    ADD COLUMN IF NOT EXISTS posting_policy TEXT NOT NULL DEFAULT 'everyone';

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conname = 'meet_conversations_posting_policy_check'
          AND conrelid = 'meet_conversations'::regclass
    ) THEN
        ALTER TABLE meet_conversations
            ADD CONSTRAINT meet_conversations_posting_policy_check
            CHECK (posting_policy IN ('everyone', 'moderators'));
    END IF;
END;
$$;
