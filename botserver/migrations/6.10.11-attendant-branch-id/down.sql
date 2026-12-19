-- Reverses 6.10.11-attendant-branch-id. Only for development rollback; the
-- current botschema models always select these branch_id columns.

ALTER TABLE attendant_queues DROP COLUMN IF EXISTS branch_id;
ALTER TABLE attendant_sessions DROP COLUMN IF EXISTS branch_id;
ALTER TABLE attendant_agent_status DROP COLUMN IF EXISTS branch_id;
ALTER TABLE attendant_canned_responses DROP COLUMN IF EXISTS branch_id;
ALTER TABLE attendant_tags DROP COLUMN IF EXISTS branch_id;
ALTER TABLE attendant_wrap_up_codes DROP COLUMN IF EXISTS branch_id;
