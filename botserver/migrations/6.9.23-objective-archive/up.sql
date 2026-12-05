-- #3249 — reversible objective lifecycle.
--
-- Archiving used to mean `DELETE /api/goals/objectives/:id`, which cascaded to
-- the key results, the check-ins and the stored grades: history was lost. The
-- only removal is now a timestamp — `archived_at` is set and nothing else is
-- touched. The row, its key results, check-ins, alignment edge, comments,
-- activity and grade all stay in place, and restoring clears the timestamp.
--
-- `archived_at` is deliberately NOT a lifecycle status: `status` keeps its own
-- meaning (draft/active/.../cancelled) so an archived objective still reports
-- what it was when it was archived, and a cancelled objective is a separate,
-- terminal decision.
ALTER TABLE okr_objectives ADD COLUMN IF NOT EXISTS archived_at TIMESTAMPTZ;

-- Every default read narrows to `archived_at IS NULL`; the archived view reads
-- the complement. One composite index serves both directions per workspace.
CREATE INDEX IF NOT EXISTS idx_okr_objectives_archived
    ON okr_objectives (org_id, branch_id, archived_at);

-- A parent may not be archived while an active child still aligns to it: the
-- child would become an active objective under an archived parent. The rule is
-- enforced in Rust (`botanalytics::goals::archive`) inside the archive
-- transaction, where the refusal can carry the blocking child ids; the database
-- only needs the reverse lookup to stay cheap.
CREATE INDEX IF NOT EXISTS idx_okr_objectives_parent
    ON okr_objectives (parent_id)
    WHERE parent_id IS NOT NULL;
