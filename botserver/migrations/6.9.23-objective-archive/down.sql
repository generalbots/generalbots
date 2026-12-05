-- #3249 — reversing the archive column. Dropping it un-archives every row,
-- which is the only way back; no objective, key result or check-in was ever
-- removed by the archive path, so nothing else needs restoring.
DROP INDEX IF EXISTS idx_okr_objectives_parent;
DROP INDEX IF EXISTS idx_okr_objectives_archived;
ALTER TABLE okr_objectives DROP COLUMN IF EXISTS archived_at;
