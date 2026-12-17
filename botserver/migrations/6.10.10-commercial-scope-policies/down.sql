DROP POLICY IF EXISTS saas_customer_service_bindings_scope ON saas_customer_service_bindings;
DROP POLICY IF EXISTS saas_commercial_record_links_scope ON saas_commercial_record_links;
ALTER TABLE saas_customer_service_bindings NO FORCE ROW LEVEL SECURITY;
ALTER TABLE saas_commercial_record_links NO FORCE ROW LEVEL SECURITY;
ALTER TABLE saas_customer_service_bindings DISABLE ROW LEVEL SECURITY;
ALTER TABLE saas_commercial_record_links DISABLE ROW LEVEL SECURITY;
