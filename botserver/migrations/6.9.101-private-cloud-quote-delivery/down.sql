DROP INDEX IF EXISTS idx_pc_deployments_quote;
DROP INDEX IF EXISTS idx_pc_deployments_org_branch;
DROP TABLE IF EXISTS private_cloud_deployments;
DROP INDEX IF EXISTS idx_pc_quote_branch;
DROP INDEX IF EXISTS idx_pc_quote_org_provider;
DROP INDEX IF EXISTS uq_pc_quote_branch_idempotency;
DROP TABLE IF EXISTS private_cloud_quote_requests;
