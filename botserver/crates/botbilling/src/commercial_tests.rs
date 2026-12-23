use super::*;
use uuid::Uuid;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn provider(id: u128, status: ProviderStatus) -> ProviderIdentity {
    ProviderIdentity {
        id: uuid(id),
        installation_id: local_installation_id(),
        operating_org_id: uuid(1000 + id),
        commercial_branch_id: uuid(2000 + id),
        slug: format!("seller-{id}"),
        display_name: format!("Seller {id}"),
        status,
        revision: 1,
    }
}

fn account(id: u128, seller_id: u128) -> CustomerAccountIdentity {
    CustomerAccountIdentity {
        id: uuid(id),
        installation_id: local_installation_id(),
        provider_id: uuid(seller_id),
        customer_org_id: uuid(3000 + id),
        customer_branch_id: uuid(4000 + id),
        service_scope: "workspace".to_string(),
        relationship_id: uuid(5000 + id),
        status: CustomerAccountStatus::Active,
        revision: 1,
    }
}

fn base_ctx(
    seller: ProviderIdentity,
    account: Option<CustomerAccountIdentity>,
    kind: ActorKind,
) -> CommercialContext {
    let mut actor = CommercialActor {
        user_id: Some(uuid(900)),
        installation_id: local_installation_id(),
        kind,
        provider_id: None,
        grant_active: false,
        customer_org_id: None,
        customer_branch_id: None,
    };
    if matches!(kind, ActorKind::CustomerAdmin | ActorKind::EndUser) {
        if let Some(a) = &account {
            actor.customer_org_id = Some(a.customer_org_id);
            actor.customer_branch_id = Some(a.customer_branch_id);
        }
    }
    if kind == ActorKind::ProviderStaff {
        actor.provider_id = Some(seller.id);
        actor.grant_active = true;
    }
    CommercialContext {
        installation_id: local_installation_id(),
        seller_org_id: seller.operating_org_id,
        seller_branch_id: seller.commercial_branch_id,
        seller,
        customer_account: account.clone(),
        customer_org_id: account.as_ref().map(|a| a.customer_org_id),
        customer_branch_id: account.as_ref().map(|a| a.customer_branch_id),
        relationship_id: account.as_ref().map(|a| a.relationship_id),
        actor,
        operation: CommercialOperation::Detail,
        multi_seller_enabled: true,
    }
}

#[test]
fn provider_staff_cannot_read_customer_documents() {
    let seller = provider(1, ProviderStatus::Active);
    let ctx = base_ctx(
        seller,
        Some(account(10, 1)),
        ActorKind::ProviderStaff,
    );
    let err = authorize_operation(&ctx, CommercialOperation::Detail)
        .expect_err("provider staff must not read customer records");
    assert_eq!(err.code, CommercialRefusalCode::Forbidden);
    assert_eq!(err.http_status(), 403);
}

#[test]
fn delegated_grant_cannot_target_another_provider() {
    let mut ctx = base_ctx(provider(1, ProviderStatus::Active), None, ActorKind::ProviderStaff);
    ctx.actor.provider_id = Some(uuid(2));
    let err = authorize_operation(&ctx, CommercialOperation::ManageOffers)
        .expect_err("a grant for provider 2 cannot manage provider 1");
    assert_eq!(err.code, CommercialRefusalCode::Forbidden);
}

#[test]
fn customer_account_cannot_be_used_by_another_provider() {
    let seller = provider(1, ProviderStatus::Active);
    let mut ctx = base_ctx(seller, Some(account(10, 1)), ActorKind::CustomerAdmin);
    if let Some(acct) = ctx.customer_account.as_mut() {
        acct.provider_id = uuid(2);
    }
    let err = authorize_operation(&ctx, CommercialOperation::Detail)
        .expect_err("cross-provider account must be refused");
    assert_eq!(err.code, CommercialRefusalCode::AccountProviderMismatch);
}

#[test]
fn switching_org_switches_account_and_cache_partition() {
    let seller_a = provider(1, ProviderStatus::Active);
    let seller_b = provider(2, ProviderStatus::Active);
    let ctx_a = base_ctx(seller_a, Some(account(10, 1)), ActorKind::CustomerAdmin);
    let ctx_b = base_ctx(seller_b, Some(account(20, 2)), ActorKind::CustomerAdmin);
    assert_ne!(
        ctx_a.cache_key("invoices", "list"),
        ctx_b.cache_key("invoices", "list")
    );
    assert!(authorize_operation(&ctx_a, CommercialOperation::List).is_ok());
    assert!(authorize_operation(&ctx_b, CommercialOperation::List).is_ok());
}

#[test]
fn unresolved_relationship_returns_no_commercial_data() {
    let ctx = base_ctx(provider(1, ProviderStatus::Active), None, ActorKind::CustomerAdmin);
    let err = authorize_operation(&ctx, CommercialOperation::List)
        .expect_err("list without account must refuse");
    assert_eq!(err.code, CommercialRefusalCode::UnresolvedRelationship);
}

#[test]
fn pause_stops_new_sales_but_preserves_existing_access() {
    let paused = provider(1, ProviderStatus::Paused);
    let ctx_read = base_ctx(paused.clone(), Some(account(10, 1)), ActorKind::CustomerAdmin);
    assert!(authorize_operation(&ctx_read, CommercialOperation::Detail).is_ok());
    assert!(authorize_operation(&ctx_read, CommercialOperation::RenewContract).is_ok());
    let err = authorize_operation(&ctx_read, CommercialOperation::CreateSale)
        .expect_err("paused provider cannot create new sales");
    assert_eq!(err.code, CommercialRefusalCode::ProviderPaused);

    let ctx_public = base_ctx(paused, None, ActorKind::EndUser);
    let err = authorize_operation(&ctx_public, CommercialOperation::ReadPublic)
        .expect_err("paused provider disappears from public signup");
    assert_eq!(err.code, CommercialRefusalCode::ProviderPaused);
}

#[test]
fn feature_rollback_stops_seller_writes_but_keeps_reads() {
    let mut ctx = base_ctx(
        provider(1, ProviderStatus::Active),
        Some(account(10, 1)),
        ActorKind::CustomerAdmin,
    );
    ctx.multi_seller_enabled = false;
    assert!(authorize_operation(&ctx, CommercialOperation::Detail).is_ok());
    let err = authorize_operation(&ctx, CommercialOperation::CreateSale)
        .expect_err("rollback must stop new seller writes");
    assert_eq!(err.code, CommercialRefusalCode::FeatureDisabled);
}

#[test]
fn actor_cannot_switch_branch_without_switching_account() {
    let seller = provider(1, ProviderStatus::Active);
    let mut ctx = base_ctx(seller, Some(account(10, 1)), ActorKind::CustomerAdmin);
    ctx.actor.customer_branch_id = Some(uuid(9999));
    let err = authorize_operation(&ctx, CommercialOperation::Detail)
        .expect_err("actor branch must match resolved account branch");
    assert_eq!(err.code, CommercialRefusalCode::CrossProviderAccess);
}

#[test]
fn local_installation_id_matches_migration_constant() {
    assert_eq!(local_installation_id().to_string(), LOCAL_INSTALLATION_ID);
}

#[test]
fn platform_admin_with_explicit_account_can_read_and_write() {
    let seller = provider(1, ProviderStatus::Active);
    let ctx = base_ctx(seller, Some(account(10, 1)), ActorKind::PlatformAdmin);
    assert!(authorize_operation(&ctx, CommercialOperation::List).is_ok());
    assert!(authorize_operation(&ctx, CommercialOperation::Mutate).is_ok());
    assert!(authorize_operation(&ctx, CommercialOperation::ManageOffers).is_ok());
}

#[test]
fn installation_mismatch_is_rejected_before_any_scope() {
    let seller = provider(1, ProviderStatus::Active);
    let mut ctx = base_ctx(seller, Some(account(10, 1)), ActorKind::CustomerAdmin);
    ctx.actor.installation_id = uuid(999);
    let err = authorize_operation(&ctx, CommercialOperation::Detail)
        .expect_err("cross-installation actor must be refused");
    assert_eq!(err.code, CommercialRefusalCode::InstallationMismatch);
    assert_eq!(err.http_status(), 403);
}

#[test]
fn two_sellers_two_customers_same_user_distinct_grants_never_mix() {
    let seller_a = provider(1, ProviderStatus::Active);
    let seller_b = provider(2, ProviderStatus::Active);
    let accounts = [
        account(10, 1),
        account(11, 1),
        account(20, 2),
        account(21, 2),
    ];
    assert_eq!(
        accounts.iter().map(|a| a.customer_branch_id).collect::<std::collections::BTreeSet<_>>().len(),
        4,
        "each customer branch is distinct"
    );
    let mut keys = std::collections::BTreeSet::new();
    for account in accounts.clone() {
        let mut ctx = base_ctx(
            if account.provider_id == seller_a.id { seller_a.clone() } else { seller_b.clone() },
            Some(account),
            ActorKind::CustomerAdmin,
        );
        // The same human belongs to every customer organization, but the
        // resolved account, seller and cache partition must still differ.
        ctx.actor.user_id = Some(uuid(42));
        assert!(authorize_operation(&ctx, CommercialOperation::List).is_ok());
        assert!(authorize_operation(&ctx, CommercialOperation::Count).is_ok());
        assert!(authorize_operation(&ctx, CommercialOperation::Search).is_ok());
        assert!(authorize_operation(&ctx, CommercialOperation::Detail).is_ok());
        assert!(keys.insert(ctx.cache_key("invoices", "list")));
    }
    assert_eq!(keys.len(), 4);

    // One person is provider staff for both sellers with distinct grants.
    let mut staff_a = base_ctx(seller_a.clone(), None, ActorKind::ProviderStaff);
    staff_a.actor.user_id = Some(uuid(42));
    let mut staff_b = base_ctx(seller_b.clone(), None, ActorKind::ProviderStaff);
    staff_b.actor.user_id = Some(uuid(42));
    assert!(authorize_operation(&staff_a, CommercialOperation::ManageOffers).is_ok());
    assert!(authorize_operation(&staff_b, CommercialOperation::ManageOffers).is_ok());
    assert_ne!(
        staff_a.cache_key("offers", "list"),
        staff_b.cache_key("offers", "list")
    );
    // A grant for seller B never authorizes seller A's context.
    staff_a.actor.provider_id = Some(seller_b.id);
    let err = authorize_operation(&staff_a, CommercialOperation::ManageOffers)
        .expect_err("distinct grant cannot cross seller boundary");
    assert_eq!(err.code, CommercialRefusalCode::Forbidden);
    // Provider staff still cannot read customer documents/conversations.
    let err = authorize_operation(
        &base_ctx(seller_b, Some(account(20, 2)), ActorKind::ProviderStaff),
        CommercialOperation::Detail,
    )
    .expect_err("staff cannot read customer records");
    assert_eq!(err.code, CommercialRefusalCode::Forbidden);
}

#[test]
fn revoking_a_grant_takes_effect_on_the_next_operation() {
    let seller = provider(1, ProviderStatus::Active);
    let mut staff = base_ctx(seller, None, ActorKind::ProviderStaff);
    assert!(authorize_operation(&staff, CommercialOperation::ManageOffers).is_ok());
    staff.actor.grant_active = false;
    let err = authorize_operation(&staff, CommercialOperation::ManageOffers)
        .expect_err("revoked grant must be refused on the next operation");
    assert_eq!(err.code, CommercialRefusalCode::Forbidden);
}

#[test]
fn unresolved_relationship_returns_no_data_for_every_scope_operation() {
    let ctx = base_ctx(provider(1, ProviderStatus::Active), None, ActorKind::CustomerAdmin);
    for operation in [
        CommercialOperation::List,
        CommercialOperation::Count,
        CommercialOperation::Search,
        CommercialOperation::Detail,
        CommercialOperation::Mutate,
        CommercialOperation::Bulk,
        CommercialOperation::Export,
        CommercialOperation::BackgroundJob,
        CommercialOperation::Event,
        CommercialOperation::CreateSale,
        CommercialOperation::RenewContract,
    ] {
        let err = authorize_operation(&ctx, operation)
            .expect_err("unresolved relationship must return no commercial data");
        assert_eq!(err.code, CommercialRefusalCode::UnresolvedRelationship);
    }
}

#[test]
fn bulk_export_jobs_and_events_require_customer_write_scope() {
    let seller = provider(1, ProviderStatus::Active);
    let account = account(10, 1);
    let admin = base_ctx(seller.clone(), Some(account.clone()), ActorKind::CustomerAdmin);
    let end_user = base_ctx(seller.clone(), Some(account.clone()), ActorKind::EndUser);
    let staff = base_ctx(seller, Some(account), ActorKind::ProviderStaff);
    for operation in [
        CommercialOperation::Bulk,
        CommercialOperation::Export,
        CommercialOperation::BackgroundJob,
        CommercialOperation::Event,
    ] {
        assert!(authorize_operation(&admin, operation).is_ok());
        assert_eq!(
            authorize_operation(&end_user, operation).expect_err("end user is read-only").code,
            CommercialRefusalCode::Forbidden
        );
        assert_eq!(
            authorize_operation(&staff, operation).expect_err("staff cannot export").code,
            CommercialRefusalCode::Forbidden
        );
    }
}

#[test]
fn rollback_after_two_sellers_wrote_preserves_reads_and_owner_identity() {
    let seller_a = provider(1, ProviderStatus::Active);
    let seller_b = provider(2, ProviderStatus::Active);
    let mut ctx_a = base_ctx(seller_a.clone(), Some(account(10, 1)), ActorKind::CustomerAdmin);
    let mut ctx_b = base_ctx(seller_b.clone(), Some(account(20, 2)), ActorKind::CustomerAdmin);
    let mut staff_a = base_ctx(seller_a.clone(), None, ActorKind::ProviderStaff);
    let mut staff_b = base_ctx(seller_b.clone(), None, ActorKind::ProviderStaff);
    for ctx in [&ctx_a, &ctx_b] {
        assert!(authorize_operation(ctx, CommercialOperation::CreateSale).is_ok());
        assert_eq!(
            authorize_operation(ctx, CommercialOperation::ManageOffers)
                .expect_err("customer admins cannot manage seller offers")
                .code,
            CommercialRefusalCode::Forbidden
        );
    }
    for staff in [&staff_a, &staff_b] {
        assert!(authorize_operation(staff, CommercialOperation::ManageOffers).is_ok());
    }
    let keys_before = [
        ctx_a.cache_key("invoices", "list"),
        ctx_b.cache_key("invoices", "list"),
    ];
    let issuers_before = [
        ctx_a.customer_account.as_ref().map(|a| a.customer_org_id),
        ctx_b.customer_account.as_ref().map(|a| a.customer_org_id),
    ];
    // Feature switch rollback stops new seller writes.
    ctx_a.multi_seller_enabled = false;
    ctx_b.multi_seller_enabled = false;
    staff_a.multi_seller_enabled = false;
    staff_b.multi_seller_enabled = false;
    for ctx in [&ctx_a, &ctx_b] {
        for operation in [
            CommercialOperation::CreateSale,
            CommercialOperation::ManageOffers,
            CommercialOperation::RegisterProvider,
        ] {
            assert_eq!(
                authorize_operation(ctx, operation).expect_err("rollback stops seller writes").code,
                CommercialRefusalCode::FeatureDisabled
            );
        }
        assert!(authorize_operation(ctx, CommercialOperation::Detail).is_ok());
        assert!(authorize_operation(ctx, CommercialOperation::List).is_ok());
        assert!(authorize_operation(ctx, CommercialOperation::RenewContract).is_ok());
    }
    for staff in [&staff_a, &staff_b] {
        assert_eq!(
            authorize_operation(staff, CommercialOperation::ManageOffers)
                .expect_err("rollback stops provider offer writes")
                .code,
            CommercialRefusalCode::FeatureDisabled
        );
    }
    assert_eq!(
        keys_before,
        [
            ctx_a.cache_key("invoices", "list"),
            ctx_b.cache_key("invoices", "list"),
        ],
        "rollback preserves the verified account scope"
    );
    assert_eq!(
        issuers_before,
        [
            ctx_a.customer_account.as_ref().map(|a| a.customer_org_id),
            ctx_b.customer_account.as_ref().map(|a| a.customer_org_id),
        ],
        "historic customer owner identity is untouched"
    );
}
