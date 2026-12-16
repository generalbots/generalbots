-- #4301/#4303/#4304/#4305 — Tasks deadlines, reminder delivery, owner replies
-- and redistribution audit trail.

ALTER TABLE tasks
    ADD COLUMN IF NOT EXISTS due_all_day BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS due_timezone TEXT,
    ADD COLUMN IF NOT EXISTS due_date_only DATE,
    ADD COLUMN IF NOT EXISTS due_revision INTEGER NOT NULL DEFAULT 0;

CREATE INDEX IF NOT EXISTS idx_tasks_due_revision ON tasks (id, due_revision);

CREATE TABLE IF NOT EXISTS task_reminder_policies (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    branch_id UUID NOT NULL,
    task_id UUID REFERENCES tasks(id) ON DELETE CASCADE,
    project_id UUID,
    scope TEXT NOT NULL DEFAULT 'task',
    status TEXT NOT NULL DEFAULT 'active',
    mode TEXT NOT NULL DEFAULT 'follow_up_only',
    advance_minutes INTEGER NOT NULL DEFAULT 60,
    grace_minutes INTEGER NOT NULL DEFAULT 30,
    max_attempts INTEGER NOT NULL DEFAULT 3,
    retry_backoff_seconds INTEGER NOT NULL DEFAULT 300,
    timezone TEXT NOT NULL DEFAULT 'UTC',
    workday_start_minute INTEGER NOT NULL DEFAULT 540,
    workday_end_minute INTEGER NOT NULL DEFAULT 1020,
    weekend_days JSONB NOT NULL DEFAULT '[0,6]'::jsonb,
    holidays JSONB NOT NULL DEFAULT '[]'::jsonb,
    escalation_lead_id UUID,
    unanswered_business_minutes INTEGER NOT NULL DEFAULT 480,
    pause_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ,
    approved_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT check_task_reminder_policy_scope CHECK (scope IN ('task','project','branch')),
    CONSTRAINT check_task_reminder_policy_status CHECK (status IN ('active','paused','expired')),
    CONSTRAINT check_task_reminder_policy_mode CHECK (mode IN ('follow_up_only','approval_required_transfer','delegated_transfer')),
    CONSTRAINT check_task_reminder_policy_advance CHECK (advance_minutes >= 0 AND advance_minutes <= 10080),
    CONSTRAINT check_task_reminder_policy_grace CHECK (grace_minutes >= 0 AND grace_minutes <= 10080),
    CONSTRAINT check_task_reminder_policy_attempts CHECK (max_attempts >= 1 AND max_attempts <= 10)
);

CREATE INDEX IF NOT EXISTS idx_task_reminder_policies_branch
    ON task_reminder_policies (branch_id, status);
CREATE INDEX IF NOT EXISTS idx_task_reminder_policies_task
    ON task_reminder_policies (task_id) WHERE task_id IS NOT NULL;

CREATE TABLE IF NOT EXISTS task_reminder_jobs (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    branch_id UUID NOT NULL,
    task_id UUID NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    policy_id UUID NOT NULL REFERENCES task_reminder_policies(id) ON DELETE CASCADE,
    recipient_id UUID NOT NULL,
    due_revision INTEGER NOT NULL,
    stage TEXT NOT NULL,
    scheduled_for TIMESTAMPTZ NOT NULL,
    status TEXT NOT NULL DEFAULT 'queued',
    attempts INTEGER NOT NULL DEFAULT 0,
    max_attempts INTEGER NOT NULL DEFAULT 3,
    next_attempt_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    claimed_by TEXT,
    claimed_at TIMESTAMPTZ,
    lease_expires_at TIMESTAMPTZ,
    delivered_at TIMESTAMPTZ,
    last_error TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT check_task_reminder_stage CHECK (stage IN ('advance','grace','escalation','followup','redistribute')),
    CONSTRAINT check_task_reminder_status CHECK (status IN ('queued','claimed','provider_accepted','delivered','failed','suppressed','acknowledged'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_task_reminder_job_key
    ON task_reminder_jobs (task_id, due_revision, recipient_id, policy_id, stage);
CREATE INDEX IF NOT EXISTS idx_task_reminder_jobs_due
    ON task_reminder_jobs (status, next_attempt_at, scheduled_for);
CREATE INDEX IF NOT EXISTS idx_task_reminder_jobs_task
    ON task_reminder_jobs (task_id, status);

CREATE TABLE IF NOT EXISTS task_deadline_responses (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    task_id UUID NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    branch_id UUID NOT NULL,
    owner_id UUID NOT NULL,
    request_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    message TEXT,
    proposed_eta TIMESTAMPTZ,
    blocker_task_id UUID REFERENCES tasks(id) ON DELETE SET NULL,
    decision TEXT NOT NULL DEFAULT 'recorded',
    decided_by UUID,
    decided_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT check_task_deadline_response_kind CHECK (kind IN ('acknowledge','eta','blocker','request_help','complete')),
    CONSTRAINT check_task_deadline_response_decision CHECK (decision IN ('recorded','pending_review','accepted','rejected'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_task_deadline_response_request
    ON task_deadline_responses (task_id, request_id);
CREATE INDEX IF NOT EXISTS idx_task_deadline_responses_task
    ON task_deadline_responses (task_id, created_at DESC);

CREATE TABLE IF NOT EXISTS task_deadline_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    branch_id UUID NOT NULL,
    task_id UUID NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
    actor_id UUID,
    event_type TEXT NOT NULL,
    detail JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_task_deadline_events_task
    ON task_deadline_events (task_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_task_deadline_events_branch
    ON task_deadline_events (branch_id, created_at DESC);
