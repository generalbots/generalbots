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
