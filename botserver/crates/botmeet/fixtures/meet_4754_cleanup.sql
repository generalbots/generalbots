-- #4754 scoped cleanup. Supply the same five psql variables as the seed file.
-- Deletes only deterministic fixture ids for this exact org/branch/bot scope.
BEGIN;
WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b,
         md5('meet-4754:schedule-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_a,
         md5('meet-4754:schedule-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_b,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_b
)
DELETE FROM meeting_polls p USING ids
WHERE p.meeting_id IN (ids.meeting_a, ids.meeting_b)
  AND p.id IN (md5('meet-4754:poll:' || ids.meeting_a::text)::uuid,
               md5('meet-4754:poll:' || ids.meeting_b::text)::uuid);

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid meeting_b
)
DELETE FROM meetings m USING ids
WHERE m.id IN (ids.meeting_a, ids.meeting_b)
  AND m.room_id IN (ids.room_a, ids.room_b);

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b,
         md5('meet-4754:schedule-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_a,
         md5('meet-4754:schedule-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid sched_b
)
DELETE FROM scheduled_meetings s USING ids
WHERE s.id IN (ids.sched_a, ids.sched_b)
  AND s.org_id = ids.org_id AND s.branch_id = ids.branch_id
  AND s.room_id IN (ids.room_a, ids.room_b)
  AND s.settings->>'fixture' = 'meet-4754';

WITH ids AS (
  SELECT :'org_id'::uuid org_id, :'branch_id'::uuid branch_id, :'bot_id'::uuid bot_id,
         md5('meet-4754:room-a:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_a,
         md5('meet-4754:room-b:' || :'org_id' || ':' || :'branch_id' || ':' || :'bot_id')::uuid room_b
)
DELETE FROM meeting_rooms r USING ids
WHERE r.id IN (ids.room_a, ids.room_b) AND r.org_id = ids.org_id
  AND r.branch_id = ids.branch_id AND r.settings->>'fixture' = 'meet-4754';
COMMIT;
