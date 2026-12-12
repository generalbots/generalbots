-- #3080 — a KYC case must be reachable from the XRM contact it belongs to, and
-- every approval/rejection must leave an append-only decision row (who decided,
-- what changed, why, and the risk score the reviewer saw). Before this
-- migration the case had no contact link and the decision was only written to
-- the process log, so the customer's owner could not read the outcome and
-- nothing survived a restart.
ALTER TABLE identity_kyc_workflows ADD COLUMN IF NOT EXISTS contact_id UUID;
CREATE INDEX IF NOT EXISTS idx_identity_kyc_workflows_contact
    ON identity_kyc_workflows (contact_id);
CREATE INDEX IF NOT EXISTS idx_identity_kyc_workflows_branch_contact
    ON identity_kyc_workflows (branch_id, contact_id);

CREATE TABLE IF NOT EXISTS identity_kyc_decisions (
    id UUID PRIMARY KEY,
    case_id UUID NOT NULL,
    branch_id UUID NOT NULL DEFAULT '00000000-0000-0000-0000-000000000000',
    actor TEXT NOT NULL,
    from_status VARCHAR(30) NOT NULL,
    to_status VARCHAR(30) NOT NULL,
    reason TEXT,
    risk_score INTEGER,
    decided_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
CREATE INDEX IF NOT EXISTS idx_identity_kyc_decisions_case
    ON identity_kyc_decisions (branch_id, case_id, decided_at);
