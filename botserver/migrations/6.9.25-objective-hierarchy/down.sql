-- #3251 — reversing the hierarchy columns. Objectives keep their rows, key
-- results, check-ins and alignment edges; only the level/unit classification is
-- dropped, so every objective falls back to the owner-based behaviour that
-- preceded the change.
DROP INDEX IF EXISTS idx_okr_objectives_unit;
DROP INDEX IF EXISTS idx_okr_objectives_level;
ALTER TABLE okr_objectives DROP CONSTRAINT IF EXISTS okr_objectives_unit_check;
ALTER TABLE okr_objectives DROP CONSTRAINT IF EXISTS okr_objectives_level_check;
ALTER TABLE okr_objectives DROP COLUMN IF EXISTS team_id;
ALTER TABLE okr_objectives DROP COLUMN IF EXISTS department_id;
ALTER TABLE okr_objectives DROP COLUMN IF EXISTS level;
