-- #3217 — goals alerts and reminders.
--
-- The goals module could decide that an objective was dying (`status`,
-- `due_date`, pace) but nothing ever told anyone: the only alert surface was an
-- unwired suite component. These two tables hold the rule set and the alert
-- history, so a threshold crossing is recorded exactly once while it stays
-- true and re-arms after the condition clears (or after an acknowledgement
-- plus a fresh crossing).
CREATE TABLE IF NOT EXISTS okr_alert_rules (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    objective_id UUID,
    key_result_id UUID,
    scope VARCHAR(20) NOT NULL DEFAULT 'key_result',
    rule_kind VARCHAR(50) NOT NULL,
    threshold_days INTEGER,
    channel VARCHAR(50) NOT NULL DEFAULT 'in_app',
    enabled BOOLEAN NOT NULL DEFAULT TRUE,
    created_by UUID,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- One rule per (branch, kind, objective, key result). The zero UUID stands in
-- for NULL so a branch-wide default cannot be duplicated.
CREATE UNIQUE INDEX IF NOT EXISTS uq_okr_alert_rules_scope
    ON okr_alert_rules (
        branch_id,
        scope,
        rule_kind,
        (COALESCE(objective_id, '00000000-0000-0000-0000-000000000000'::uuid)),
        (COALESCE(key_result_id, '00000000-0000-0000-0000-000000000000'::uuid))
    );
CREATE INDEX IF NOT EXISTS idx_okr_alert_rules_branch
    ON okr_alert_rules (branch_id, enabled);

CREATE TABLE IF NOT EXISTS okr_alerts (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    bot_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    rule_id UUID,
    rule_kind VARCHAR(50) NOT NULL,
    scope VARCHAR(20) NOT NULL,
    objective_id UUID,
    key_result_id UUID,
    owner_id UUID,
    severity VARCHAR(20) NOT NULL DEFAULT 'warning',
    code VARCHAR(100) NOT NULL,
    state VARCHAR(20) NOT NULL DEFAULT 'open',
    payload JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    acked_at TIMESTAMPTZ,
    acked_by UUID,
    resolved_at TIMESTAMPTZ
);

-- No duplicate while the alert is live (open or acknowledged). `resolved` rows
-- drop out of the index, so the next crossing inserts a fresh alert.
CREATE UNIQUE INDEX IF NOT EXISTS uq_okr_alerts_live
    ON okr_alerts (
        branch_id,
        rule_kind,
        scope,
        (COALESCE(objective_id, '00000000-0000-0000-0000-000000000000'::uuid)),
        (COALESCE(key_result_id, '00000000-0000-0000-0000-000000000000'::uuid))
    )
    WHERE state <> 'resolved';
CREATE INDEX IF NOT EXISTS idx_okr_alerts_branch_state
    ON okr_alerts (branch_id, state, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_okr_alerts_key_result
    ON okr_alerts (branch_id, key_result_id, created_at DESC);
