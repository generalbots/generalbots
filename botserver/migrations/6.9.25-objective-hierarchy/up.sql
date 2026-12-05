-- #3251 — organization hierarchy on objectives.
--
-- The goals module only knew `owner_id` and an unused `parent_id`: objectives
-- could be nested, but nothing said whether a node was a company, department,
-- team or individual objective, and there was no department/team scope to
-- align within. This migration adds the three columns the hierarchy contract
-- needs and nothing else:
--
--   level          company | department | team | individual
--   department_id  the department a department/team objective belongs to
--   team_id        the team a team objective belongs to
--
-- Backfill is deliberately empty. `level` defaults to `individual` (the level
-- an owner-based objective already had) and both unit ids stay NULL, so every
-- existing objective is visible exactly as before: the migration reassigns
-- nobody and hides nothing. Rows are promoted to another level only by an
-- explicit write, which the API validates.
ALTER TABLE okr_objectives
    ADD COLUMN IF NOT EXISTS level VARCHAR(20) NOT NULL DEFAULT 'individual';
ALTER TABLE okr_objectives ADD COLUMN IF NOT EXISTS department_id UUID;
ALTER TABLE okr_objectives ADD COLUMN IF NOT EXISTS team_id UUID;

-- The API validates the same pairs (`botanalytics::goals::hierarchy`); the
-- database check is the second line so a manual UPDATE cannot store a
-- department objective with no department, or a company objective inside a
-- team.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'okr_objectives_level_check'
    ) THEN
        ALTER TABLE okr_objectives
            ADD CONSTRAINT okr_objectives_level_check
            CHECK (level IN ('company', 'department', 'team', 'individual'));
    END IF;
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conname = 'okr_objectives_unit_check'
    ) THEN
        ALTER TABLE okr_objectives
            ADD CONSTRAINT okr_objectives_unit_check
            CHECK (
                (level = 'company'
                    AND department_id IS NULL
                    AND team_id IS NULL)
                OR (level = 'department'
                    AND department_id IS NOT NULL
                    AND team_id IS NULL)
                OR (level = 'team'
                    AND department_id IS NOT NULL
                    AND team_id IS NOT NULL)
                OR (level = 'individual')
            );
    END IF;
END $$;

-- The list filters by level and by unit inside one workspace; the tree reads
-- every live objective of the workspace, so both directions get one index.
CREATE INDEX IF NOT EXISTS idx_okr_objectives_level
    ON okr_objectives (org_id, branch_id, level, archived_at);
CREATE INDEX IF NOT EXISTS idx_okr_objectives_unit
    ON okr_objectives (org_id, branch_id, department_id, team_id);
