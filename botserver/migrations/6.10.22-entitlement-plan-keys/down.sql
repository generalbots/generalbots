DROP TABLE IF EXISTS organization_entitlement_overages;
DROP TABLE IF EXISTS entitlement_plan_review;
ALTER TABLE billing_recurring DROP CONSTRAINT IF EXISTS billing_recurring_plan_key_check;
ALTER TABLE billing_recurring DROP COLUMN IF EXISTS plan_key;
