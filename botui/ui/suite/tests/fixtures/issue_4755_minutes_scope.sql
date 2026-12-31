-- #4755 app-local synthetic scope fixture.
-- Run only against a disposable database with Minutes schema installed.
-- The transaction is always rolled back; no rows are persisted.
BEGIN;

-- Two branch fixtures make cross-branch leakage visible. Fixed IDs and
-- ON CONFLICT make this block safe to execute repeatedly in the transaction.
INSERT INTO minutes_meetings
  (id, title, meeting_date, duration_minutes, participants, status, created_at, branch_id)
VALUES
  ('47550000-0000-4000-8000-000000000001', 'Synthetic meeting A', NOW() + INTERVAL '1 hour', 30, '["Alice","Bob"]'::jsonb, 'scheduled', NOW(), '47550000-0000-4000-8000-0000000000a1'),
  ('47550000-0000-4000-8000-000000000002', 'Synthetic meeting B', NOW() + INTERVAL '1 hour', 30, '["Alice","Bob"]'::jsonb, 'scheduled', NOW(), '47550000-0000-4000-8000-0000000000b2')
ON CONFLICT (id) DO NOTHING;

INSERT INTO minutes_transcripts (id, meeting_id, content, language, word_count, created_at, branch_id)
VALUES
  ('47550000-0000-4000-8000-000000000011', '47550000-0000-4000-8000-000000000001', E'Alice: Review the launch schedule.\nBob: Confirm the deadline for team A.', 'en-US', 12, NOW(), '47550000-0000-4000-8000-0000000000a1'),
  ('47550000-0000-4000-8000-000000000012', '47550000-0000-4000-8000-000000000002', E'Alice: Review the launch schedule.\nBob: Confirm the deadline for team B.', 'en-US', 12, NOW(), '47550000-0000-4000-8000-0000000000b2')
ON CONFLICT (id) DO NOTHING;

INSERT INTO minutes_documents (id, meeting_id, title, kind, content, version, status, created_at, updated_at, branch_id)
VALUES
  ('47550000-0000-4000-8000-000000000021', '47550000-0000-4000-8000-000000000001', 'Synthetic minutes A', 'minutes', 'Agenda: launch review. Decision: confirm schedule.', 1, 'draft', NOW(), NOW(), '47550000-0000-4000-8000-0000000000a1'),
  ('47550000-0000-4000-8000-000000000022', '47550000-0000-4000-8000-000000000002', 'Synthetic minutes B', 'minutes', 'Agenda: launch review. Decision: confirm schedule.', 1, 'draft', NOW(), NOW(), '47550000-0000-4000-8000-0000000000b2')
ON CONFLICT (id) DO NOTHING;

INSERT INTO minutes_actions (id, meeting_id, title, owner, due, priority, notes, status, created_at, branch_id)
VALUES
  ('47550000-0000-4000-8000-000000000031', '47550000-0000-4000-8000-000000000001', 'Synthetic action A', 'Sample A', NOW() + INTERVAL '1 day', 'medium', '', 'open', NOW(), '47550000-0000-4000-8000-0000000000a1'),
  ('47550000-0000-4000-8000-000000000033', '47550000-0000-4000-8000-000000000001', 'Confirm deadline A', 'Reviewer A', NOW() + INTERVAL '2 days', 'medium', '', 'open', NOW(), '47550000-0000-4000-8000-0000000000a1'),
  ('47550000-0000-4000-8000-000000000032', '47550000-0000-4000-8000-000000000002', 'Synthetic action B', 'Sample B', NOW() + INTERVAL '1 day', 'medium', '', 'open', NOW(), '47550000-0000-4000-8000-0000000000b2'),
  ('47550000-0000-4000-8000-000000000034', '47550000-0000-4000-8000-000000000002', 'Confirm deadline B', 'Reviewer B', NOW() + INTERVAL '2 days', 'medium', '', 'open', NOW(), '47550000-0000-4000-8000-0000000000b2')
ON CONFLICT (id) DO NOTHING;

INSERT INTO minutes_attendance (id, meeting_id, attendee, status, created_at, branch_id)
VALUES
  ('47550000-0000-4000-8000-000000000041', '47550000-0000-4000-8000-000000000001', 'Sample A', 'confirmed', NOW(), '47550000-0000-4000-8000-0000000000a1'),
  ('47550000-0000-4000-8000-000000000042', '47550000-0000-4000-8000-000000000002', 'Sample B', 'confirmed', NOW(), '47550000-0000-4000-8000-0000000000b2')
ON CONFLICT (id) DO NOTHING;

INSERT INTO minutes_signatures (id, document_id, signer, signed_at, created_at, branch_id)
VALUES
  ('47550000-0000-4000-8000-000000000051', '47550000-0000-4000-8000-000000000021', 'Sample A', NOW(), NOW(), '47550000-0000-4000-8000-0000000000a1'),
  ('47550000-0000-4000-8000-000000000052', '47550000-0000-4000-8000-000000000022', 'Sample B', NOW(), NOW(), '47550000-0000-4000-8000-0000000000b2')
ON CONFLICT (id) DO NOTHING;

-- Assert the expected per-branch shape. Rerunning this file is idempotent
-- because every insert has a deterministic key and ON CONFLICT handling.
DO $$
DECLARE
  a_count integer;
  b_count integer;
BEGIN
  SELECT count(*) INTO a_count FROM minutes_meetings WHERE branch_id = '47550000-0000-4000-8000-0000000000a1';
  SELECT count(*) INTO b_count FROM minutes_meetings WHERE branch_id = '47550000-0000-4000-8000-0000000000b2';
  IF a_count <> 1 OR b_count <> 1
     OR (SELECT count(*) FROM minutes_transcripts WHERE branch_id = '47550000-0000-4000-8000-0000000000a1') <> 1
     OR (SELECT count(*) FROM minutes_transcripts WHERE branch_id = '47550000-0000-4000-8000-0000000000b2') <> 1
     OR (SELECT count(*) FROM minutes_documents WHERE branch_id = '47550000-0000-4000-8000-0000000000a1') <> 1
     OR (SELECT count(*) FROM minutes_documents WHERE branch_id = '47550000-0000-4000-8000-0000000000b2') <> 1
     OR (SELECT count(*) FROM minutes_actions WHERE branch_id = '47550000-0000-4000-8000-0000000000a1') <> 2
     OR (SELECT count(*) FROM minutes_actions WHERE branch_id = '47550000-0000-4000-8000-0000000000b2') <> 2
     OR (SELECT count(*) FROM minutes_attendance WHERE branch_id = '47550000-0000-4000-8000-0000000000a1') <> 1
     OR (SELECT count(*) FROM minutes_attendance WHERE branch_id = '47550000-0000-4000-8000-0000000000b2') <> 1
     OR (SELECT count(*) FROM minutes_signatures WHERE branch_id = '47550000-0000-4000-8000-0000000000a1') <> 1
     OR (SELECT count(*) FROM minutes_signatures WHERE branch_id = '47550000-0000-4000-8000-0000000000b2') <> 1 THEN
    RAISE EXCEPTION 'Minutes synthetic fixture has unexpected per-branch row counts';
  END IF;
END $$;

ROLLBACK;
