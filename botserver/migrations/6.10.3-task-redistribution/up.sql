-- #4311 — durable redistribution decisions, idempotency and cooldown history.
CREATE TABLE IF NOT EXISTS task_redistribution_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    branch_id UUID NOT NULL,
    task_id UUID NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    request_id TEXT NOT NULL,
    actor_id UUID,
    from_assignee_id UUID,
    to_assignee_id UUID,
    decision VARCHAR(20) NOT NULL DEFAULT 'moved',
    reason TEXT NOT NULL,
    policy JSONB NOT NULL DEFAULT '{}'::jsonb,
    result JSONB,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_task_redistribution_request
    ON task_redistribution_events (branch_id, request_id);
CREATE INDEX IF NOT EXISTS idx_task_redistribution_events_task
    ON task_redistribution_events (task_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_task_redistribution_events_branch
    ON task_redistribution_events (branch_id, created_at DESC);
