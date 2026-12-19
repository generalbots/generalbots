-- Transaction-local row policies for the shared commercial scope (#4225).
--
-- Scoped queries set `gb.commercial.installation_id`, `seller_id`,
-- `customer_account_id` and `customer_branch_id` with set_config(..., true)
-- inside one transaction (see commercial_scope.rs). When a setting is absent
-- (migration/backfill/admin summary jobs) the policy stays open so additive
-- rollouts and reporting are not broken; once a scope is set every row is
-- constrained to that installation, seller and customer account.

ALTER TABLE saas_commercial_record_links ENABLE ROW LEVEL SECURITY;
ALTER TABLE saas_commercial_record_links FORCE ROW LEVEL SECURITY;
ALTER TABLE saas_customer_service_bindings ENABLE ROW LEVEL SECURITY;
ALTER TABLE saas_customer_service_bindings FORCE ROW LEVEL SECURITY;

DROP POLICY IF EXISTS saas_commercial_record_links_scope ON saas_commercial_record_links;
CREATE POLICY saas_commercial_record_links_scope ON saas_commercial_record_links
    USING (
        COALESCE(current_setting('gb.commercial.installation_id', true), '') = ''
        OR (
            installation_id = NULLIF(current_setting('gb.commercial.installation_id', true), '')::uuid
            AND (
                COALESCE(current_setting('gb.commercial.seller_id', true), '') = ''
                OR provider_id = NULLIF(current_setting('gb.commercial.seller_id', true), '')::uuid
            )
            AND (
                COALESCE(current_setting('gb.commercial.customer_account_id', true), '') IN ('', 'none')
                OR customer_account_id = NULLIF(current_setting('gb.commercial.customer_account_id', true), '')::uuid
            )
        )
    )
    WITH CHECK (
        COALESCE(current_setting('gb.commercial.installation_id', true), '') = ''
        OR (
            installation_id = NULLIF(current_setting('gb.commercial.installation_id', true), '')::uuid
            AND (
                COALESCE(current_setting('gb.commercial.seller_id', true), '') = ''
                OR provider_id = NULLIF(current_setting('gb.commercial.seller_id', true), '')::uuid
            )
            AND (
                COALESCE(current_setting('gb.commercial.customer_account_id', true), '') IN ('', 'none')
                OR customer_account_id = NULLIF(current_setting('gb.commercial.customer_account_id', true), '')::uuid
            )
        )
    );

DROP POLICY IF EXISTS saas_customer_service_bindings_scope ON saas_customer_service_bindings;
CREATE POLICY saas_customer_service_bindings_scope ON saas_customer_service_bindings
    USING (
        COALESCE(current_setting('gb.commercial.installation_id', true), '') = ''
        OR (
            installation_id = NULLIF(current_setting('gb.commercial.installation_id', true), '')::uuid
            AND (
                COALESCE(current_setting('gb.commercial.seller_id', true), '') = ''
                OR provider_id = NULLIF(current_setting('gb.commercial.seller_id', true), '')::uuid
            )
            AND (
                COALESCE(current_setting('gb.commercial.customer_account_id', true), '') IN ('', 'none')
                OR customer_account_id = NULLIF(current_setting('gb.commercial.customer_account_id', true), '')::uuid
            )
        )
    )
    WITH CHECK (
        COALESCE(current_setting('gb.commercial.installation_id', true), '') = ''
        OR (
            installation_id = NULLIF(current_setting('gb.commercial.installation_id', true), '')::uuid
            AND (
                COALESCE(current_setting('gb.commercial.seller_id', true), '') = ''
                OR provider_id = NULLIF(current_setting('gb.commercial.seller_id', true), '')::uuid
            )
            AND (
                COALESCE(current_setting('gb.commercial.customer_account_id', true), '') IN ('', 'none')
                OR customer_account_id = NULLIF(current_setting('gb.commercial.customer_account_id', true), '')::uuid
            )
        )
    );
