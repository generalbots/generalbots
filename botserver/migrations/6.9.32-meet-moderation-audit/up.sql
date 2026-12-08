CREATE TABLE IF NOT EXISTS meet_moderation_audit (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    conversation_id UUID NOT NULL REFERENCES meet_conversations(id) ON DELETE CASCADE,
    actor_id UUID NOT NULL,
    target_id UUID,
    message_id UUID,
    action TEXT NOT NULL,
    reason TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_meet_moderation_audit_room_created
    ON meet_moderation_audit (conversation_id, created_at DESC);
