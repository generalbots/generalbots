-- Reverts #3231. The table had no reader, so no rows are restored; the DDL
-- matches what the database held before the drop: `6.0.14-01-goals` created it,
-- `6.5.15.1-consolidated` added the org/branch foreign keys and
-- `6.5.23-branch-scope-cleanup` made `branch_id` NOT NULL with a cascading
-- reference.
CREATE TABLE IF NOT EXISTS okr_alignments (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id UUID NOT NULL,
    bot_id UUID NOT NULL,
    child_objective_id UUID NOT NULL REFERENCES okr_objectives(id) ON DELETE CASCADE,
    parent_objective_id UUID NOT NULL REFERENCES okr_objectives(id) ON DELETE CASCADE,
    alignment_type VARCHAR(50) NOT NULL DEFAULT 'supports',
    weight DECIMAL(3,2) NOT NULL DEFAULT 1.0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    branch_id UUID NOT NULL REFERENCES branches(id) ON DELETE CASCADE,
    UNIQUE(child_objective_id, parent_objective_id)
);

ALTER TABLE ONLY okr_alignments
    ADD CONSTRAINT fk_okr_alignments_org_id
    FOREIGN KEY (org_id) REFERENCES organizations(org_id) ON DELETE CASCADE;

CREATE INDEX IF NOT EXISTS idx_okr_alignments_org_bot ON okr_alignments(org_id, bot_id);
CREATE INDEX IF NOT EXISTS idx_okr_alignments_child ON okr_alignments(child_objective_id);
CREATE INDEX IF NOT EXISTS idx_okr_alignments_parent ON okr_alignments(parent_objective_id);
CREATE INDEX IF NOT EXISTS idx_okr_alignments_branch_id ON okr_alignments(branch_id);
