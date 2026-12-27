use super::*;
use crate::saas_provider_policy::ProviderRegistrySnapshot;

fn provider(status: ProviderStatus, settlement: &str) -> ProviderRecord {
    ProviderRecord {
        id: Uuid::from_u128(10),
        installation_id: Uuid::from_u128(1),
        operating_org_id: Uuid::from_u128(100),
        commercial_branch_id: Uuid::from_u128(200),
        slug: "alpha".to_string(),
        display_name: "Alpha".to_string(),
        status,
        revision: 1,
        settlement_status: settlement.to_string(),
        offers_published: true,
    }
}

fn offer(id: u128, status: &str, price: i64, host: Option<&str>) -> OfferReadinessInput {
    OfferReadinessInput {
        id: Uuid::from_u128(id),
        provider_id: Uuid::from_u128(10),
        slug: format!("plan-{id}"),
        display_name: format!("Plan {id}"),
        status: status.to_string(),
        price_cents: price,
        currency: "USD".to_string(),
        delivery_host: host.map(str::to_string),
        revision: 1,
    }
}

fn verified_domain() -> DomainRecord {
    DomainRecord {
        provider_id: Uuid::from_u128(10),
        normalized_host: "shop.example.com".to_string(),
        verified: true,
        revoked: false,
    }
}

#[test]
fn readiness_uses_published_offers_not_the_stale_provider_flag() {
    let provider = provider(ProviderStatus::Active, "configured");
    let draft_only = evaluate_provider_readiness(&provider, &[], &[offer(1, "draft", 0, None)]);
    assert!(!draft_only.ready);
    assert!(draft_only
        .missing
        .contains(&CommercialRefusalCode::OfferNotPublished));
    assert_eq!(draft_only.published_offer_count, 0);

    let published = evaluate_provider_readiness(
        &provider,
        &[],
        &[offer(2, "published", 0, None)],
    );
    assert!(published.ready);
    assert_eq!(published.ready_offer_count, 1);
    assert!(published.missing.is_empty());
}

#[test]
fn custom_link_requires_verified_active_domain() {
    let provider = provider(ProviderStatus::Active, "configured");
    let published = [offer(1, "published", 1500, Some("shop.example.com"))];

    let missing_domain = evaluate_provider_readiness(&provider, &[], &published);
    assert!(!missing_domain.ready);
    assert!(missing_domain
        .missing
        .contains(&CommercialRefusalCode::DomainUnverified));

    let revoked = [DomainRecord {
        revoked: true,
        ..verified_domain()
    }];
    let revoked_readiness = evaluate_provider_readiness(&provider, &revoked, &published);
    assert!(!revoked_readiness.ready);
    assert!(revoked_readiness
        .missing
        .contains(&CommercialRefusalCode::DomainUnverified));

    let ready = evaluate_provider_readiness(&provider, &[verified_domain()], &published);
    assert!(ready.ready);
}

#[test]
fn listed_provider_may_use_platform_url_without_custom_domain() {
    let provider = provider(ProviderStatus::Active, "unconfigured");
    let free_platform =
        evaluate_provider_readiness(&provider, &[], &[offer(1, "published", 0, None)]);
    assert!(free_platform.ready);

    let paid_platform =
        evaluate_provider_readiness(&provider, &[], &[offer(2, "published", 1500, None)]);
    assert!(!paid_platform.ready);
    assert!(paid_platform
        .missing
        .contains(&CommercialRefusalCode::SettlementUnconfigured));
}

#[test]
fn paid_published_offer_requires_configured_settlement() {
    let unconfigured = provider(ProviderStatus::Active, "unconfigured");
    let input = [offer(1, "published", 2500, Some("shop.example.com"))];
    let readiness = evaluate_provider_readiness(&unconfigured, &[verified_domain()], &input);
    assert!(!readiness.ready);
    assert!(readiness
        .missing
        .contains(&CommercialRefusalCode::SettlementUnconfigured));

    let configured = provider(ProviderStatus::Active, "configured");
    let configured_readiness =
        evaluate_provider_readiness(&configured, &[verified_domain()], &input);
    assert!(configured_readiness.ready);
}

#[test]
fn paused_and_retired_providers_are_never_sale_ready() {
    let input = [offer(1, "published", 0, None)];
    let paused = evaluate_provider_readiness(
        &provider(ProviderStatus::Paused, "configured"),
        &[],
        &input,
    );
    assert!(!paused.ready);
    assert!(paused.missing.contains(&CommercialRefusalCode::ProviderPaused));

    let retired = evaluate_provider_readiness(
        &provider(ProviderStatus::Retired, "configured"),
        &[],
        &input,
    );
    assert!(!retired.ready);
    assert!(retired.missing.contains(&CommercialRefusalCode::ProviderRetired));
}

#[test]
fn readiness_ignores_offers_owned_by_another_provider() {
    let provider = provider(ProviderStatus::Active, "configured");
    let mut foreign = offer(1, "published", 0, None);
    foreign.provider_id = Uuid::from_u128(99);
    let readiness = evaluate_provider_readiness(&provider, &[], &[foreign]);
    assert!(!readiness.ready);
    assert!(readiness
        .missing
        .contains(&CommercialRefusalCode::OfferNotPublished));
}

#[test]
fn impact_preview_accepts_only_pause_or_retire() {
    assert_eq!(validate_impact_action(None).ok().as_deref(), Some("pause"));
    assert_eq!(
        validate_impact_action(Some(" Retire ")).ok().as_deref(),
        Some("retire")
    );
    assert_eq!(
        validate_impact_action(Some("rename"))
            .expect_err("rename is not an impact action")
            .code,
        CommercialRefusalCode::InvalidInput
    );
}

#[test]
fn readiness_does_not_depend_on_registry_snapshot_defaults() {
    // A snapshot with a default provider must not change per-provider
    // readiness: only the explicit offer/domain/settlement facts count.
    let provider = provider(ProviderStatus::Active, "configured");
    let snapshot = ProviderRegistrySnapshot {
        installation_id: Uuid::from_u128(1),
        default_provider_id: Some(Uuid::from_u128(99)),
        revision: 5,
        organizations: Vec::new(),
        branches: Vec::new(),
        providers: vec![provider.clone()],
        domains: vec![verified_domain()],
    };
    let readiness = evaluate_provider_readiness(
        &provider,
        &snapshot.domains,
        &[offer(1, "published", 1500, Some("shop.example.com"))],
    );
    assert!(readiness.ready);
}
