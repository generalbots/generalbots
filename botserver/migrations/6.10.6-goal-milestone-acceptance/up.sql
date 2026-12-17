-- #4270 — key results linked to durable engineering milestones and their
-- append-only sign-off history. The link keeps the milestone UUID plus the
-- source UID so a contractor schedule revision can re-resolve it; the event
-- history is never rewritten when a gate is reopened.

CREATE TABLE IF NOT EXISTS goal_milestone_links (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    key_result_id UUID NOT NULL REFERENCES okr_key_results(id) ON DELETE CASCADE,
    project_id UUID NOT NULL,
    milestone_id UUID NOT NULL,
    milestone_source_uid BIGINT,
    measurement_mode VARCHAR(20) NOT NULL DEFAULT 'evidence_only',
    acceptance_criteria TEXT,
    approver_id UUID,
    active BOOLEAN NOT NULL DEFAULT TRUE,
    created_by UUID NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT goal_milestone_links_mode_check
        CHECK (measurement_mode IN ('evidence_only', 'accepted', 'committed'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_goal_milestone_links_pair
    ON goal_milestone_links (org_id, branch_id, key_result_id, project_id, milestone_id);
CREATE INDEX IF NOT EXISTS idx_goal_milestone_links_key_result
    ON goal_milestone_links (key_result_id) WHERE active = TRUE;
CREATE INDEX IF NOT EXISTS idx_goal_milestone_links_project
    ON goal_milestone_links (org_id, branch_id, project_id) WHERE active = TRUE;

CREATE TABLE IF NOT EXISTS goal_milestone_events (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    link_id UUID NOT NULL REFERENCES goal_milestone_links(id) ON DELETE CASCADE,
    key_result_id UUID NOT NULL REFERENCES okr_key_results(id) ON DELETE CASCADE,
    project_id UUID NOT NULL,
    milestone_id UUID NOT NULL,
    event_type VARCHAR(20) NOT NULL,
    project_revision BIGINT NOT NULL DEFAULT 0,
    evidence_ref TEXT,
    note TEXT,
    actor_id UUID NOT NULL,
    idempotency_key VARCHAR(128),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT goal_milestone_events_type_check
        CHECK (event_type IN ('submitted', 'accepted', 'rejected', 'reopened'))
);

CREATE UNIQUE INDEX IF NOT EXISTS uq_goal_milestone_events_idempotency
    ON goal_milestone_events (org_id, branch_id, link_id, idempotency_key)
    WHERE idempotency_key IS NOT NULL;
CREATE INDEX IF NOT EXISTS idx_goal_milestone_events_link
    ON goal_milestone_events (link_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_goal_milestone_events_key_result
    ON goal_milestone_events (key_result_id, created_at DESC);
