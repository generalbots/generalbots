-- #4425 — Attendant handlers scope reads/writes by branch_id, but existing
-- databases created before branch_id was added to the consolidated migration
-- never received the column on the attendant tables (same failure class as
-- 6.9.58-ticket-tables-branch-id). GET /api/attendant/sessions, /agents and
-- /queues returned 500 "column attendant_sessions.branch_id does not exist".
-- Idempotent so fresh installs from the consolidated migration keep working.

ALTER TABLE attendant_queues ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE attendant_sessions ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE attendant_agent_status ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE attendant_canned_responses ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE attendant_tags ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE attendant_wrap_up_codes ADD COLUMN IF NOT EXISTS branch_id UUID;

UPDATE attendant_queues t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE attendant_sessions t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE attendant_agent_status t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE attendant_canned_responses t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE attendant_tags t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE attendant_wrap_up_codes t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;
