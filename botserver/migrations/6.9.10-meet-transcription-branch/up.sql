-- #3049 — every Meet transcript is read by the Minutes tab with a branch
-- predicate, but the consolidated migration only added the foreign key to
-- meeting_transcriptions.branch_id: hosts migrated from an older schema never
-- got the column, so the transcription insert failed with a 500 and the
-- Transcrições reader errored out. Idempotent because some databases do have it.
ALTER TABLE meeting_transcriptions
    ADD COLUMN IF NOT EXISTS branch_id uuid;

ALTER TABLE meeting_transcriptions
    DROP CONSTRAINT IF EXISTS fk_meeting_transcriptions_branch_id;

ALTER TABLE meeting_transcriptions
    ADD CONSTRAINT fk_meeting_transcriptions_branch_id
    FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_meeting_transcriptions_branch_id
    ON meeting_transcriptions (branch_id);
