ALTER TABLE meet_conversations
    DROP CONSTRAINT IF EXISTS meet_conversations_posting_policy_check;

ALTER TABLE meet_conversations
    DROP COLUMN IF EXISTS posting_policy;
