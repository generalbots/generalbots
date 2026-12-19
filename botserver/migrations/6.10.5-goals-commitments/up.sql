-- #4280 — versioned approved commitments for Goals key results.
--
-- A draft key result stays quick to edit. Once an engineering key result is
-- approved, its baseline, target, unit, measurement method, direction,
-- tolerance, weight, deadline, owner, evidence source and linked project
-- revision are frozen in an append-only revision row. Pending/rejected
-- revisions are proposals; only an approved revision moves the active key
-- result. Check-ins record the revision that produced their measurement
-- definition, so historical reports, pinned grades and manual overrides stay
-- attached to the definition they were measured against.
CREATE TABLE IF NOT EXISTS okr_commitment_revisions (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    branch_id UUID NOT NULL,
    objective_id UUID NOT NULL REFERENCES okr_objectives(id) ON DELETE CASCADE,
    key_result_id UUID NOT NULL REFERENCES okr_key_results(id) ON DELETE CASCADE,
    revision INTEGER NOT NULL,
    status VARCHAR(20) NOT NULL DEFAULT 'pending',
    baseline NUMERIC(15,2) NOT NULL DEFAULT 0,
    target_value NUMERIC(15,2) NOT NULL,
    unit VARCHAR(50),
    measurement_method VARCHAR(100) NOT NULL,
    direction VARCHAR(20) NOT NULL,
    tolerance NUMERIC(15,4) NOT NULL DEFAULT 0,
    weight NUMERIC(6,3) NOT NULL DEFAULT 1,
    deadline DATE,
    owner_id UUID NOT NULL,
    evidence_source VARCHAR(500),
    project_revision VARCHAR(200),
    reason TEXT,
    evidence TEXT,
    proposed_by UUID NOT NULL,
    proposed_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    approved_by UUID,
    approved_at TIMESTAMPTZ,
    rejected_by UUID,
    rejected_at TIMESTAMPTZ,
    effective_at TIMESTAMPTZ,
    base_revision INTEGER NOT NULL DEFAULT 0,
    previous_grade JSONB NOT NULL DEFAULT '{}'::jsonb,
    impact_snapshot JSONB NOT NULL DEFAULT '{}'::jsonb,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT okr_commitment_revisions_unique UNIQUE (key_result_id, revision),
    CONSTRAINT okr_commitment_revisions_revision_check CHECK (revision >= 1),
    CONSTRAINT okr_commitment_revisions_status_check
        CHECK (status IN ('pending', 'approved', 'rejected')),
    CONSTRAINT okr_commitment_revisions_direction_check
        CHECK (direction IN ('higher_is_better', 'lower_is_better')),
    CONSTRAINT okr_commitment_revisions_weight_check CHECK (weight > 0),
    CONSTRAINT okr_commitment_revisions_tolerance_check CHECK (tolerance >= 0)
);

CREATE INDEX IF NOT EXISTS idx_okr_commitment_revisions_key_result
    ON okr_commitment_revisions (key_result_id, revision);
CREATE INDEX IF NOT EXISTS idx_okr_commitment_revisions_scope
    ON okr_commitment_revisions (org_id, branch_id, status, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_okr_commitment_revisions_objective
    ON okr_commitment_revisions (objective_id);

-- A check-in stays attached to the approved measurement definition (revision)
-- that scored it. Legacy rows read revision 0 ("before approved commitments").
ALTER TABLE okr_checkins
    ADD COLUMN IF NOT EXISTS commitment_revision INTEGER NOT NULL DEFAULT 0;
