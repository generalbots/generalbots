-- #4754 synthetic Meet UAT fixture. Poll rows use the legacy backend mapping: meetings.id = meeting_rooms.id, meetings.room_id = meeting_rooms.id; meeting_polls.meeting_id references meetings.id. Run with psql -v branch_id=... -v org_id=... -v bot_id=... -v alice_id=... -v bob_id=...
-- Deterministic IDs are scope-derived; metadata-only recordings stay payload-free and the
-- recording-ready/transcript-ready pair references the deterministic meet_ready_media.webm fixture.
BEGIN;

WITH scope AS (
  SELECT :'org_id'::uuid AS org_id, :'branch_id'::uuid AS branch_id,
         :'bot_id'::uuid AS bot_id, :'alice_id'::uuid AS alice_id,
         :'bob_id'::uuid AS bob_id
), ids AS (
  SELECT *,
    md5('meet-4754:room-a:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid AS room_a,
    md5('meet-4754:room-b:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid AS room_b,
    md5('meet-4754:schedule-a:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid AS sched_a,
    md5('meet-4754:schedule-b:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid AS sched_b,
    md5('meet-4754:room-a:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid AS meeting_a,
    md5('meet-4754:room-b:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid AS meeting_b
  FROM scope
), room_rows AS (
  INSERT INTO meeting_rooms
    (id, org_id, branch_id, bot_id, room_code, name, description, created_by,
     max_participants, is_recording, is_transcribing, status, settings, created_at, updated_at)
  SELECT room_id, org_id, branch_id, bot_id, room_code, room_name, description, alice_id,
         8, FALSE, FALSE, 'scheduled', settings, TIMESTAMPTZ '2026-01-01 00:00:00+00', TIMESTAMPTZ '2026-01-01 00:00:00+00'
  FROM ids CROSS JOIN LATERAL (VALUES
    (room_a, 'GB4754-' || substr(md5(room_a::text), 1, 8), 'Synthetic planning room A', 'First deterministic synthetic room.'),
    (room_b, 'GB4754-' || substr(md5(room_b::text), 1, 8), 'Synthetic planning room B', 'Second deterministic synthetic room.')
  ) AS r(room_id, room_code, room_name, description)
  CROSS JOIN LATERAL (SELECT jsonb_build_object('fixture','meet-4754','synthetic',true,'bot_id',ids.bot_id) AS settings) cfg
  ON CONFLICT (id) DO NOTHING
  RETURNING id
)
INSERT INTO scheduled_meetings
  (id, org_id, branch_id, bot_id, room_id, title, description, organizer_id,
   scheduled_start, scheduled_end, timezone, recurrence_rule, attendees, settings,
   status, reminder_sent, created_at, updated_at)
SELECT schedule_id, org_id, branch_id, bot_id, room_id, title, description, alice_id,
       start_at, start_at + INTERVAL '30 minutes', 'UTC', NULL,
       jsonb_build_array(jsonb_build_object('user_id', alice_id, 'name', 'Alice (synthetic)'),
                         jsonb_build_object('user_id', bob_id, 'name', 'Bob (synthetic)'),
                         jsonb_build_object('bot_id', bot_id)),
       jsonb_build_object('fixture','meet-4754','synthetic',true,'bot_id',bot_id),
       'scheduled', FALSE, TIMESTAMPTZ '2026-01-01 00:00:00+00', TIMESTAMPTZ '2026-01-01 00:00:00+00'
FROM ids CROSS JOIN LATERAL (VALUES
  (sched_a, room_a, 'GB4754 synthetic check-in A', TIMESTAMPTZ '2030-01-15 15:00:00+00', 'Scheduled Alice/Bob room A.'),
  (sched_b, room_b, 'GB4754 synthetic check-in B', TIMESTAMPTZ '2030-01-16 16:00:00+00', 'Scheduled Alice/Bob room B.')
) AS s(schedule_id, room_id, title, start_at, description)
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         :'alice_id'::uuid alice_id, :'bob_id'::uuid bob_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b,
         md5('meet-4754:schedule-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_a,
         md5('meet-4754:schedule-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_b,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_b
), rooms AS (
  SELECT room_a room_id, sched_a schedule_id, meeting_a meeting_id, 'A' label FROM ids
  UNION ALL SELECT room_b, sched_b, meeting_b, 'B' FROM ids
)
INSERT INTO meeting_participants
  (id, room_id, user_id, participant_name, email, role, is_bot, is_active,
   has_video, has_audio, joined_at, created_at)
SELECT md5('meet-4754:participant:' || rooms.label || ':' || person.user_id::text)::uuid,
       rooms.room_id, person.user_id, person.display_name, NULL, person.role,
       FALSE, TRUE, FALSE, FALSE, TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00'
FROM rooms CROSS JOIN (SELECT alice_id user_id, 'Alice (synthetic)' display_name, 'host' role FROM ids
                       UNION ALL SELECT bob_id, 'Bob (synthetic)', 'participant' FROM ids) person
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         :'alice_id'::uuid alice_id, :'bob_id'::uuid bob_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b,
         md5('meet-4754:schedule-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_a,
         md5('meet-4754:schedule-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_b,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_b
)
INSERT INTO meetings (id, scheduled_meeting_id, room_id, title, status, started_at, created_at)
SELECT meeting_id, schedule_id, room_id, 'GB4754 synthetic meeting ' || label, 'active',
       TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00'
FROM (SELECT room_a room_id, sched_a schedule_id, meeting_a meeting_id, 'A' label FROM ids
      UNION ALL SELECT room_b, sched_b, meeting_b, 'B' FROM ids) m
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         :'alice_id'::uuid alice_id, :'bob_id'::uuid bob_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b
), participants AS (
  SELECT p.id, p.room_id, p.user_id, p.participant_name
  FROM meeting_participants p JOIN ids ON p.room_id IN (ids.room_a, ids.room_b)
)
INSERT INTO meeting_chat_messages
  (id, room_id, participant_id, sender_name, message_type, content, is_system_message, metadata, created_at)
SELECT md5('meet-4754:chat:' || participants.room_id::text || ':' || participants.user_id::text)::uuid,
       participants.room_id, participants.id, participants.participant_name, 'text',
       CASE WHEN participants.user_id = ids.alice_id THEN 'Synthetic UAT: agenda is ready.'
            ELSE 'Synthetic UAT: received, thank you.' END,
       FALSE, jsonb_build_object('fixture','meet-4754','synthetic',true),
       TIMESTAMPTZ '2030-01-01 00:01:00+00'
FROM participants CROSS JOIN ids
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         :'alice_id'::uuid alice_id, :'bob_id'::uuid bob_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_b
)
INSERT INTO meeting_polls
  (id, meeting_id, created_by, question, poll_type, options_json, is_anonymous,
   allow_multiple, is_active, results_json, created_at)
SELECT md5('meet-4754:poll:' || meeting_id::text)::uuid, meeting_id, alice_id,
       'Synthetic UAT: proceed with the sample agenda?', 'single',
       '["Yes","Needs follow-up"]', FALSE, FALSE, TRUE,
       '{"counts":[1,1]}', TIMESTAMPTZ '2030-01-01 00:02:00+00'
FROM (SELECT meeting_a meeting_id FROM ids UNION ALL SELECT meeting_b FROM ids) m CROSS JOIN ids
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b
)
INSERT INTO meeting_recordings
  (id, room_id, org_id, branch_id, bot_id, recording_type, file_url, file_size,
   duration_seconds, status, started_at, stopped_at, processed_at, metadata, created_at, updated_at)
SELECT md5('meet-4754:recording:' || rec.label || ':' || ids.org_id::text || ':' || ids.branch_id::text || ':' || ids.bot_id::text)::uuid,
       rec.room_id, ids.org_id, ids.branch_id, ids.bot_id, 'synthetic-metadata', NULL, 0, 0, 'ready',
       TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00',
       TIMESTAMPTZ '2030-01-01 00:00:00+00',
       jsonb_build_object('fixture','meet-4754','synthetic',true,'metadata_only',true,
                          'artifact','no media payload','bot_id',ids.bot_id,'label',rec.label),
       TIMESTAMPTZ '2030-01-01 00:00:00+00', TIMESTAMPTZ '2030-01-01 00:00:00+00'
FROM ids CROSS JOIN LATERAL (VALUES (room_a,'recording-a'), (room_b,'recording-b')) rec(room_id,label)
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         :'alice_id'::uuid alice_id, :'bob_id'::uuid bob_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b
), recs AS (
  SELECT md5('meet-4754:recording:recording-a:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid recording_id,
         room_a room_id, 'A' label FROM ids
  UNION ALL
  SELECT md5('meet-4754:recording:recording-b:' || org_id::text || ':' || branch_id::text || ':' || bot_id::text)::uuid,
         room_b, 'B' FROM ids
), speakers AS (
  SELECT p.id participant_id, p.room_id, p.participant_name
  FROM meeting_participants p JOIN ids ON p.room_id IN (ids.room_a, ids.room_b)
  WHERE p.role = 'host'
)
INSERT INTO meeting_transcriptions
  (id, room_id, recording_id, org_id, branch_id, bot_id, participant_id, speaker_name,
   content, start_time, end_time, confidence, language, is_final, metadata, created_at)
SELECT md5('meet-4754:transcript:' || recs.label || ':' || speakers.room_id::text)::uuid,
       recs.room_id, recs.recording_id, ids.org_id, ids.branch_id, ids.bot_id, speakers.participant_id,
       speakers.participant_name, 'Synthetic transcript: sample agenda reviewed.',
       0.000, 3.250, 1.000, 'en', TRUE,
       jsonb_build_object('fixture','meet-4754','synthetic',true,'metadata_only',true),
       TIMESTAMPTZ '2030-01-01 00:03:00+00'
FROM recs JOIN speakers USING (room_id) CROSS JOIN ids
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         :'alice_id'::uuid alice_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:recording-ready:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid recording_ready,
         md5('meet-4754:participant:A:' || :'alice_id'::text)::uuid host_participant
)
INSERT INTO meeting_recordings
  (id, room_id, org_id, branch_id, bot_id, recording_type, file_url, file_size,
   duration_seconds, status, started_at, stopped_at, processed_at, metadata, created_at, updated_at)
SELECT recording_ready, room_a, org_id, branch_id, bot_id, 'synthetic-ready',
       '/api/meet/rooms/' || room_a || '/recordings/' || recording_ready || '/file',
       1637, 1, 'ready',
       TIMESTAMPTZ '2030-01-02 00:00:00+00', TIMESTAMPTZ '2030-01-02 00:00:01+00',
       TIMESTAMPTZ '2030-01-02 00:00:02+00',
       jsonb_build_object('fixture','meet-4754','synthetic',true,'metadata_only',false,
                          'ready_media',true,'media_file','meet_ready_media.webm',
                          'media_bytes',1637,'label','recording-ready'),
       TIMESTAMPTZ '2030-01-02 00:00:00+00', TIMESTAMPTZ '2030-01-02 00:00:00+00'
FROM ids
ON CONFLICT (id) DO NOTHING;

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:recording-ready:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid recording_ready,
         md5('meet-4754:participant:A:' || :'alice_id'::text)::uuid host_participant,
         md5('meet-4754:transcript-ready:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid transcript_ready
)
INSERT INTO meeting_transcriptions
  (id, room_id, recording_id, org_id, branch_id, bot_id, participant_id, speaker_name,
   content, start_time, end_time, confidence, language, is_final, metadata, created_at)
SELECT transcript_ready, room_a, recording_ready, org_id, branch_id, bot_id, host_participant,
       'Alice (synthetic)', 'Synthetic transcript: ready recording reviewed.',
       0.000, 1.000, 1.000, 'en', TRUE,
       jsonb_build_object('fixture','meet-4754','synthetic',true,'metadata_only',false,
                          'ready_media',true,'recording_id',recording_ready),
       TIMESTAMPTZ '2030-01-02 00:01:00+00'
FROM ids
ON CONFLICT (id) DO NOTHING;

COMMIT;
