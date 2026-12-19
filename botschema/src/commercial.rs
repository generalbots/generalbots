//! SaaS provider registry and commercial account scope (#4224, #4225).
//!
//! Canonical Diesel schema for `6.9.100-saas-providers-and-accounts`. These
//! tables sit beside the existing organization/branch/billing identities and
//! never rename the historic `org_id`/`branch_id` columns on older tables.

diesel::table! {
    saas_installations (id) {
        id -> Uuid,
        slug -> Varchar,
        display_name -> Varchar,
        is_local -> Bool,
        default_provider_id -> Nullable<Uuid>,
        multi_seller_enabled -> Bool,
        revision -> BigInt,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_providers (id) {
        id -> Uuid,
        installation_id -> Uuid,
        operating_org_id -> Uuid,
        commercial_branch_id -> Uuid,
        slug -> Varchar,
        display_name -> Varchar,
        status -> Varchar,
        revision -> BigInt,
        settlement_status -> Varchar,
        offers_published -> Bool,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_provider_domains (provider_id, normalized_host) {
        provider_id -> Uuid,
        normalized_host -> Varchar,
        verified_at -> Nullable<Timestamptz>,
        revoked_at -> Nullable<Timestamptz>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    saas_provider_grants (id) {
        id -> Uuid,
        installation_id -> Uuid,
        provider_id -> Uuid,
        grantee_user_id -> Uuid,
        role -> Varchar,
        status -> Varchar,
        revision -> BigInt,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_provider_offers (id) {
        id -> Uuid,
        installation_id -> Uuid,
        provider_id -> Uuid,
        slug -> Varchar,
        display_name -> Varchar,
        status -> Varchar,
        price_cents -> BigInt,
        currency -> Varchar,
        delivery_host -> Nullable<Varchar>,
        revision -> BigInt,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        billing_period -> Varchar,
    }
}

diesel::table! {
    saas_customer_accounts (id) {
        id -> Uuid,
        installation_id -> Uuid,
        provider_id -> Uuid,
        customer_org_id -> Uuid,
        status -> Varchar,
        revision -> BigInt,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_customer_service_bindings (id) {
        id -> Uuid,
        installation_id -> Uuid,
        provider_id -> Uuid,
        customer_account_id -> Uuid,
        customer_org_id -> Uuid,
        customer_branch_id -> Uuid,
        service_scope -> Varchar,
        status -> Varchar,
        revision -> BigInt,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_commercial_record_links (id) {
        id -> Uuid,
        installation_id -> Uuid,
        provider_id -> Uuid,
        customer_account_id -> Uuid,
        record_type -> Varchar,
        record_id -> Uuid,
        legal_issuer_org_id -> Nullable<Uuid>,
        historic_owner_org_id -> Nullable<Uuid>,
        status -> Varchar,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_legacy_owner_mappings (id) {
        id -> Uuid,
        installation_id -> Uuid,
        source_table -> Varchar,
        source_id -> Uuid,
        source_org_id -> Nullable<Uuid>,
        source_branch_id -> Nullable<Uuid>,
        approved_provider_id -> Uuid,
        approved_customer_account_id -> Uuid,
        approved_by -> Uuid,
        reason -> Text,
        confidence -> Varchar,
        status -> Varchar,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_reconciliation_runs (id) {
        id -> Uuid,
        installation_id -> Uuid,
        status -> Varchar,
        dry_run -> Bool,
        last_source_table -> Nullable<Varchar>,
        last_source_id -> Nullable<Uuid>,
        checkpoint -> Jsonb,
        counts -> Jsonb,
        currency_totals -> Jsonb,
        started_by -> Nullable<Uuid>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    saas_reconciliation_quarantine (id) {
        id -> Uuid,
        run_id -> Uuid,
        installation_id -> Uuid,
        source_table -> Varchar,
        source_id -> Uuid,
        reason -> Varchar,
        details -> Jsonb,
        status -> Varchar,
        created_at -> Timestamptz,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diesel::sql_types::{BigInt, Bool, Nullable, Uuid, Varchar};
    use diesel::{Column, Expression, Table};

    #[test]
    fn provider_registry_primary_keys_and_columns_are_pinned() {
        fn assert_pk<T, K>()
        where
            T: Table<PrimaryKey = K>,
        {
        }
        fn expects_varchar<T: Expression<SqlType = Varchar>>() {}
        fn expects_bigint<T: Expression<SqlType = BigInt>>() {}
        fn expects_bool<T: Expression<SqlType = Bool>>() {}

        assert_pk::<saas_installations::table, saas_installations::id>();
        assert_pk::<saas_providers::table, saas_providers::id>();
        assert_pk::<saas_customer_accounts::table, saas_customer_accounts::id>();
        assert_pk::<saas_customer_service_bindings::table, saas_customer_service_bindings::id>();
        assert_pk::<saas_reconciliation_runs::table, saas_reconciliation_runs::id>();

        assert_eq!(saas_providers::installation_id::NAME, "installation_id");
        assert_eq!(saas_providers::operating_org_id::NAME, "operating_org_id");
        assert_eq!(saas_providers::commercial_branch_id::NAME, "commercial_branch_id");
        assert_eq!(saas_providers::revision::NAME, "revision");
        expects_varchar::<saas_providers::status>();
        expects_bigint::<saas_providers::revision>();
        expects_bool::<saas_installations::multi_seller_enabled>();

        assert_eq!(saas_customer_accounts::provider_id::NAME, "provider_id");
        assert_eq!(saas_customer_accounts::customer_org_id::NAME, "customer_org_id");
        assert_eq!(
            saas_customer_service_bindings::customer_account_id::NAME,
            "customer_account_id"
        );
        assert_eq!(
            saas_customer_service_bindings::customer_branch_id::NAME,
            "customer_branch_id"
        );
    }

    #[test]
    fn installation_default_and_domain_verification_fields_are_nullable() {
        fn expects_nullable_uuid<T: Expression<SqlType = Nullable<Uuid>>>() {}
        fn expects_nullable_timestamptz<
            T: Expression<SqlType = Nullable<diesel::sql_types::Timestamptz>>,
        >() {
        }

        expects_nullable_uuid::<saas_installations::default_provider_id>();
        expects_nullable_timestamptz::<saas_provider_domains::verified_at>();
        expects_nullable_timestamptz::<saas_provider_domains::revoked_at>();
        expect_domain_key(
            saas_provider_domains::provider_id::NAME,
            saas_provider_domains::normalized_host::NAME,
        );
    }

    fn expect_domain_key(provider: &str, host: &str) {
        assert_eq!(provider, "provider_id");
        assert_eq!(host, "normalized_host");
    }
}
