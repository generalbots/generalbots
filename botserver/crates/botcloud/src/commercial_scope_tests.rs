#[cfg(test)]
mod tests {
    use crate::commercial_scope::{
        authorize_scoped_job_or_event, authorize_scoped_notification, refusal_json,
        scope_guc_values, ScopedConnectionState, ScopedResultCache,
    };
    use botbilling::commercial::{
        local_installation_id, ActorKind, CommercialActor, CommercialContext,
        CommercialOperation, CommercialRefusal, CommercialRefusalCode, CustomerAccountIdentity,
        CustomerAccountStatus, ProviderIdentity, ProviderStatus,
    };
    use uuid::Uuid;

    fn seller(id: u128) -> ProviderIdentity {
        ProviderIdentity {
            id: Uuid::from_u128(id),
            installation_id: local_installation_id(),
            operating_org_id: Uuid::from_u128(1000 + id),
            commercial_branch_id: Uuid::from_u128(2000 + id),
            slug: format!("seller-{id}"),
            display_name: format!("Seller {id}"),
            status: ProviderStatus::Active,
            revision: 1,
        }
    }

    fn account(id: u128, provider_id: u128) -> CustomerAccountIdentity {
        CustomerAccountIdentity {
            id: Uuid::from_u128(id),
            installation_id: local_installation_id(),
            provider_id: Uuid::from_u128(provider_id),
            customer_org_id: Uuid::from_u128(3000 + id),
            customer_branch_id: Uuid::from_u128(4000 + id),
            service_scope: "workspace".to_string(),
            relationship_id: Uuid::from_u128(5000 + id),
            status: CustomerAccountStatus::Active,
            revision: 1,
        }
    }

    fn context(provider: ProviderIdentity, customer: CustomerAccountIdentity) -> CommercialContext {
        let customer_org_id = Some(customer.customer_org_id);
        let customer_branch_id = Some(customer.customer_branch_id);
        let relationship_id = Some(customer.relationship_id);
        let actor = CommercialActor {
            user_id: Some(Uuid::from_u128(42)),
            installation_id: local_installation_id(),
            kind: ActorKind::CustomerAdmin,
            provider_id: None,
            grant_active: false,
            customer_org_id,
            customer_branch_id,
        };
        CommercialContext {
            installation_id: local_installation_id(),
            seller_org_id: provider.operating_org_id,
            seller_branch_id: provider.commercial_branch_id,
            seller: provider,
            customer_org_id,
            customer_branch_id,
            relationship_id,
            customer_account: Some(customer),
            actor,
            operation: CommercialOperation::List,
            multi_seller_enabled: true,
        }
    }

    #[test]
    fn refusal_json_keeps_machine_code_and_message() {
        let err = CommercialRefusal::new(
            CommercialRefusalCode::CrossProviderAccess,
            "The actor cannot read this account.",
        );
        let parsed: serde_json::Value =
            serde_json::from_str(&refusal_json(&err)).expect("json");
        assert_eq!(parsed["error"].as_str(), Some("cross_provider_access"));
        assert_eq!(parsed["message"].as_str(), Some("The actor cannot read this account."));
    }

    #[test]
    fn reused_connection_and_warm_cache_clear_between_accounts() {
        let ctx_a = context(seller(1), account(10, 1));
        let ctx_b = context(seller(2), account(20, 2));
        let mut cache = ScopedResultCache::default();
        cache.insert_for(&ctx_a, "invoices", "list", "A".to_string());
        cache.insert_for(&ctx_b, "invoices", "list", "B".to_string());
        assert_eq!(cache.get_for(&ctx_a, "invoices", "list"), Some("A"));
        assert_eq!(cache.get_for(&ctx_b, "invoices", "list"), Some("B"));
        assert_eq!(cache.len(), 2);
        cache.invalidate_context(&ctx_a, &["invoices"], "list");
        assert_eq!(cache.get_for(&ctx_a, "invoices", "list"), None);
        assert_eq!(cache.get_for(&ctx_b, "invoices", "list"), Some("B"));

        let mut connection = ScopedConnectionState::default();
        connection.enter(&ctx_a);
        let gucs = scope_guc_values(&ctx_a);
        assert_eq!(gucs[1], ("gb.commercial.seller_id", ctx_a.seller.id.to_string()));
        assert_eq!(gucs[2], ("gb.commercial.customer_account_id", ctx_a.customer_account.as_ref().map(|a| a.id.to_string()).unwrap_or_default()));
        assert_ne!(gucs, scope_guc_values(&ctx_b));
        // Next operation on the same pooled connection for another account.
        connection.clear();
        assert_eq!(connection, ScopedConnectionState::default());
        connection.enter(&ctx_b);
        assert_eq!(connection.customer_account_id, ctx_b.customer_account.as_ref().map(|a| a.id));
        assert_ne!(connection.customer_account_id, ctx_a.customer_account.as_ref().map(|a| a.id));
    }

    #[test]
    fn job_and_event_partitions_are_context_bound() {
        let ctx = context(seller(1), account(10, 1));
        let job = authorize_scoped_job_or_event(
            &ctx,
            CommercialOperation::BackgroundJob,
            "invoice",
            Uuid::from_u128(700),
        )
        .expect("customer admin job");
        assert_eq!(job.customer_account_id, Uuid::from_u128(10));
        assert!(job.cache_key.contains(&Uuid::from_u128(10).to_string()));
        let event = authorize_scoped_job_or_event(
            &ctx,
            CommercialOperation::Event,
            "invoice",
            Uuid::from_u128(700),
        )
        .expect("customer admin event");
        assert_eq!(event.installation_id, ctx.installation_id);
        let notification = authorize_scoped_notification(&ctx, "invoice", Uuid::from_u128(700))
            .expect("customer admin notification");
        assert_ne!(notification.cache_key, job.cache_key);
        assert!(notification.cache_key.contains("notifications"));
        let other = context(seller(2), account(20, 2));
        assert_ne!(job.cache_key, other.cache_key("jobs", "invoice:00000000-0000-0000-0000-0000000002bc"));
        assert_eq!(
            authorize_scoped_job_or_event(&ctx, CommercialOperation::List, "invoice", Uuid::from_u128(700))
                .expect_err("list is not a job").code,
            CommercialRefusalCode::InvalidInput
        );
    }
}
