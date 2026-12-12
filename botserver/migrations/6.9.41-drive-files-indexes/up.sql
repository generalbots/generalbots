-- Drive hot paths were sequential scans: `drive_files` had 239M seq_scans on
-- srv1 because `file_path`, `(branch_id, path)` and `indexed` were unindexed.
-- Every monitor also loaded the whole table per bot (#3332, #3333).

-- Deduplicate before promoting (branch_id, path) to UNIQUE. Keep the newest
-- row for each pair; older duplicates came from concurrent monitor upserts.
WITH ranked AS (
    SELECT id,
           row_number() OVER (
               PARTITION BY branch_id, path
               ORDER BY updated_at DESC NULLS LAST,
                        created_at DESC NULLS LAST,
                        id DESC
           ) AS rn
    FROM drive_files
)
DELETE FROM drive_files d
USING ranked r
WHERE d.id = r.id AND r.rn > 1;

CREATE INDEX IF NOT EXISTS idx_drive_files_file_path
    ON drive_files(file_path);

-- The earlier ad-hoc index from the incident hotfix is superseded by the
-- unique one below.
DROP INDEX IF EXISTS idx_drive_files_branch_path;

CREATE UNIQUE INDEX IF NOT EXISTS idx_drive_files_branch_path_unique
    ON drive_files(branch_id, path);

CREATE INDEX IF NOT EXISTS idx_drive_files_pending
    ON drive_files(indexed) WHERE indexed = false;

CREATE INDEX IF NOT EXISTS idx_drive_files_file_type
    ON drive_files(file_type);
