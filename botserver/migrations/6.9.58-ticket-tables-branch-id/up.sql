-- #3515 — `GET /api/tickets/sla` returned 500
--   column ticket_sla_policies.branch_id does not exist
--
-- 6.0.8-01-tickets creates the ticket tables without branch_id
-- (up.sql:40-52). 6.5.15.1-consolidated adds the column in its idempotent DO
-- block (up.sql:26-62, array entry at line 42) and in the CREATE TABLE bodies
-- (up.sql:2811-2823), but that file is a fresh-install accelerator: a database
-- that already ran 6.5.15.1 before the column was added to it never executes
-- that block again. Same failure class as 6.9.10-meet-transcription-branch.
--
-- The botschema models and the handlers select/filter branch_id for all five
-- ticket tables (botschema/src/tickets.rs:36,73,95,117,133 and
-- bottickets/src/ui/sla_queue.rs:267), so the column is genuinely required.
-- Every statement is idempotent because databases installed from the
-- consolidated migration already have it.

ALTER TABLE support_tickets ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE ticket_canned_responses ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE ticket_categories ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE ticket_sla_policies ADD COLUMN IF NOT EXISTS branch_id UUID;
ALTER TABLE ticket_tags ADD COLUMN IF NOT EXISTS branch_id UUID;

-- Backfill legacy rows from their bot so the new branch predicate keeps
-- existing policies/categories/tags visible instead of hiding them.
UPDATE support_tickets t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE ticket_canned_responses t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE ticket_categories t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE ticket_sla_policies t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

UPDATE ticket_tags t
SET branch_id = b.branch_id
FROM bots b
WHERE t.bot_id = b.id AND t.branch_id IS NULL;

-- Match the constraints 6.5.15.1-consolidated declares (up.sql:3348-3358).
ALTER TABLE support_tickets
    DROP CONSTRAINT IF EXISTS fk_support_tickets_branch_id;
ALTER TABLE support_tickets
    ADD CONSTRAINT fk_support_tickets_branch_id
    FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL;

ALTER TABLE ticket_canned_responses
    DROP CONSTRAINT IF EXISTS fk_ticket_canned_responses_branch_id;
ALTER TABLE ticket_canned_responses
    ADD CONSTRAINT fk_ticket_canned_responses_branch_id
    FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL;

ALTER TABLE ticket_categories
    DROP CONSTRAINT IF EXISTS fk_ticket_categories_branch_id;
ALTER TABLE ticket_categories
    ADD CONSTRAINT fk_ticket_categories_branch_id
    FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL;

ALTER TABLE ticket_sla_policies
    DROP CONSTRAINT IF EXISTS fk_ticket_sla_policies_branch_id;
ALTER TABLE ticket_sla_policies
    ADD CONSTRAINT fk_ticket_sla_policies_branch_id
    FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL;

ALTER TABLE ticket_tags
    DROP CONSTRAINT IF EXISTS fk_ticket_tags_branch_id;
ALTER TABLE ticket_tags
    ADD CONSTRAINT fk_ticket_tags_branch_id
    FOREIGN KEY (branch_id) REFERENCES branches(id) ON DELETE SET NULL;

CREATE INDEX IF NOT EXISTS idx_support_tickets_branch_id
    ON support_tickets (branch_id);
CREATE INDEX IF NOT EXISTS idx_ticket_canned_responses_branch_id
    ON ticket_canned_responses (branch_id);
CREATE INDEX IF NOT EXISTS idx_ticket_categories_branch_id
    ON ticket_categories (branch_id);
CREATE INDEX IF NOT EXISTS idx_ticket_sla_policies_branch_id
    ON ticket_sla_policies (branch_id);
CREATE INDEX IF NOT EXISTS idx_ticket_tags_branch_id
    ON ticket_tags (branch_id);
