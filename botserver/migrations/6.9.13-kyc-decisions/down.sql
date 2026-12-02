DROP INDEX IF EXISTS idx_identity_kyc_decisions_case;
DROP TABLE IF EXISTS identity_kyc_decisions;
DROP INDEX IF EXISTS idx_identity_kyc_workflows_branch_contact;
DROP INDEX IF EXISTS idx_identity_kyc_workflows_contact;
ALTER TABLE identity_kyc_workflows DROP COLUMN IF EXISTS contact_id;
