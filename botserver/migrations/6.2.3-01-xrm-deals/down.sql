-- Rollback: 6.2.3-xrm-deals
-- ============================================

-- 1. Drop indexes
DROP INDEX IF EXISTS idx_xrm_deals_org_bot;
DROP INDEX IF EXISTS idx_xrm_deals_contact;
DROP INDEX IF EXISTS idx_xrm_deals_account;
DROP INDEX IF EXISTS idx_xrm_deals_stage;
DROP INDEX IF EXISTS idx_xrm_deals_owner;
DROP INDEX IF EXISTS idx_xrm_deals_source;

-- 2. Remove deal_id from xrm_activities
ALTER TABLE xrm_activities DROP COLUMN IF EXISTS deal_id;

-- 3. Drop xrm_deals table
DROP TABLE IF EXISTS xrm_deals CASCADE;

-- 4. Drop xrm_deal_segments table
DROP TABLE IF EXISTS xrm_deal_segments;

-- 5. Recreate old tables (for rollback)
-- Note: These need to be recreated from backup or previous schema
-- This is a placeholder - in production, you'd restore from backup
