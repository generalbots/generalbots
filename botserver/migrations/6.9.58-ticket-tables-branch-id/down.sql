-- Reverses 6.9.58-ticket-tables-branch-id. Only use this while rolling that
-- migration back in development: the current botschema models always select
-- branch_id, so dropping the columns makes the ticket endpoints fail again.

DROP INDEX IF EXISTS idx_ticket_tags_branch_id;
DROP INDEX IF EXISTS idx_ticket_sla_policies_branch_id;
DROP INDEX IF EXISTS idx_ticket_categories_branch_id;
DROP INDEX IF EXISTS idx_ticket_canned_responses_branch_id;
DROP INDEX IF EXISTS idx_support_tickets_branch_id;

ALTER TABLE ticket_tags DROP CONSTRAINT IF EXISTS fk_ticket_tags_branch_id;
ALTER TABLE ticket_sla_policies DROP CONSTRAINT IF EXISTS fk_ticket_sla_policies_branch_id;
ALTER TABLE ticket_categories DROP CONSTRAINT IF EXISTS fk_ticket_categories_branch_id;
ALTER TABLE ticket_canned_responses DROP CONSTRAINT IF EXISTS fk_ticket_canned_responses_branch_id;
ALTER TABLE support_tickets DROP CONSTRAINT IF EXISTS fk_support_tickets_branch_id;

ALTER TABLE ticket_tags DROP COLUMN IF EXISTS branch_id;
ALTER TABLE ticket_sla_policies DROP COLUMN IF EXISTS branch_id;
ALTER TABLE ticket_categories DROP COLUMN IF EXISTS branch_id;
ALTER TABLE ticket_canned_responses DROP COLUMN IF EXISTS branch_id;
ALTER TABLE support_tickets DROP COLUMN IF EXISTS branch_id;
