DROP INDEX IF EXISTS idx_meeting_transcriptions_branch_id;
ALTER TABLE meeting_transcriptions DROP CONSTRAINT IF EXISTS fk_meeting_transcriptions_branch_id;
ALTER TABLE meeting_transcriptions DROP COLUMN IF EXISTS branch_id;
