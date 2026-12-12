-- Restores the 6.2.3 declaration (FK to the legacy `xrm_leads` table). Rows
-- created by the XRM since this migration points at `xrm_deals`, so rolling
-- back requires detaching them first.
UPDATE xrm_deals d
   SET lead_id = NULL
 WHERE d.lead_id IS NOT NULL
   AND NOT EXISTS (SELECT 1 FROM xrm_leads l WHERE l.id = d.lead_id);

ALTER TABLE xrm_deals DROP CONSTRAINT IF EXISTS xrm_deals_lead_id_fkey;

ALTER TABLE xrm_deals
    ADD CONSTRAINT xrm_deals_lead_id_fkey
    FOREIGN KEY (lead_id) REFERENCES xrm_leads(id);
