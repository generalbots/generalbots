-- #4416 — publishing to a marketing list queues `marketing_contacts` ids in
-- `marketing_recipients.contact_id`, but the legacy FK introduced in 6.2.4
-- still referenced `xrm_contacts(id)` and rejected every new publish with
-- "violates foreign key constraint marketing_recipients_contact_id_fkey".
-- The column is polymorphic by design (new publishes use marketing_contacts,
-- legacy automation triggers still use xrm_contacts), so drop the stale FK.
ALTER TABLE marketing_recipients
    DROP CONSTRAINT IF EXISTS marketing_recipients_contact_id_fkey;
