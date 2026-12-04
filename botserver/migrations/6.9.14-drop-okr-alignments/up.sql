-- #3231 — alignment is `okr_objectives.parent_id` only (#3220). The
-- many-to-many `okr_alignments` table was left behind with no reader and no
-- writer in the workspace, so it only offered a second alignment model that
-- could drift from the tree the goals API actually serves.
DROP TABLE IF EXISTS okr_alignments CASCADE;
