use std::collections::HashMap;

use super::*;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn snapshot(installation_id: Uuid) -> ProviderRegistrySnapshot {
    let orgs: Vec<OrgRef> = (1..=5)
        .map(|i| OrgRef {
            id: uuid(installation_id.as_u128() * 100 + i),
            slug: format!("org-{i}"),
            name: format!("Organization {i}"),
            is_active: true,
        })
        .collect();
    let branches: Vec<BranchRef> = (1..=5)
        .map(|i| BranchRef {
            id: uuid(installation_id.as_u128() * 1000 + i),
            org_id: uuid(installation_id.as_u128() * 100 + i),
            name: format!("Main {i}"),
            slug: format!("main-{i}"),
            is_active: true,
        })
        .collect();
    ProviderRegistrySnapshot {
        installation_id,
        default_provider_id: None,
        revision: 1,
        organizations: orgs,
        branches,
        providers: Vec::new(),
        domains: Vec::new(),
    }
}

fn register_input(
    snap: &ProviderRegistrySnapshot,
    org_idx: u128,
    slug: &str,
    status: ProviderStatus,
) -> RegisterProviderInput {
    RegisterProviderInput {
        installation_id: snap.installation_id,
        operating_org_id: uuid(snap.installation_id.as_u128() * 100 + org_idx),
        commercial_branch_id: uuid(snap.installation_id.as_u128() * 1000 + org_idx),
        slug: slug.to_string(),
        display_name: format!("Seller {slug}"),
        requested_status: status,
        make_default: false,
    }
}

fn push_provider(
    snap: &mut ProviderRegistrySnapshot,
    id: u128,
    org_idx: u128,
    slug: &str,
    status: ProviderStatus,
) -> ProviderRecord {
    let record = ProviderRecord {
        id: uuid(id),
        installation_id: snap.installation_id,
        operating_org_id: uuid(snap.installation_id.as_u128() * 100 + org_idx),
        commercial_branch_id: uuid(snap.installation_id.as_u128() * 1000 + org_idx),
        slug: slug.to_string(),
        display_name: format!("Seller {slug}"),
        status,
        revision: 1,
        settlement_status: "unconfigured".to_string(),
        offers_published: false,
    };
    snap.providers.push(record.clone());
    record
}

#[test]
fn four_independent_providers_coexist_on_one_installation() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let mut ids = Vec::new();
    for (i, slug) in ["alpha", "beta", "gamma", "delta"].iter().enumerate() {
        let input = register_input(&snap, i as u128 + 1, slug, ProviderStatus::Active);
        let normalized = validate_registration(&input, &snap).expect("registration");
        assert_eq!(normalized.slug, *slug);
        let rec = push_provider(&mut snap, 100 + i as u128, i as u128 + 1, slug, ProviderStatus::Active);
        ids.push(rec.id);
    }
    assert_eq!(snap.providers.len(), 4);
    assert_eq!(snap.active_provider_count(), 4);
    assert_eq!(snap.default_provider_id, None);
    assert!(ids.iter().all(|id| snap.provider(*id).is_some()));
}

#[test]
fn a_second_installation_has_its_own_default_and_list() {
    let mut first = snapshot(uuid(1));
    let mut second = snapshot(uuid(2));
    let first_rec = push_provider(&mut first, 1, 1, "alpha", ProviderStatus::Active);
    first.default_provider_id = Some(first_rec.id);
    first.revision = 2;
    let second_input = register_input(&second, 1, "alpha", ProviderStatus::Active);
    validate_registration(&second_input, &second).expect("same slug on another installation");
    let second_rec = push_provider(&mut second, 2, 1, "alpha", ProviderStatus::Active);
    assert_eq!(first.default_provider_id, Some(first_rec.id));
    assert_eq!(second.default_provider_id, None);
    assert_eq!(second_rec.id, uuid(2));
    assert_ne!(first.installation_id, second.installation_id);
}

#[test]
fn duplicate_slug_and_branch_of_another_org_fail_safely() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);

    let duplicate = register_input(&snap, 2, "ALPHA", ProviderStatus::Draft);
    assert_eq!(
        validate_registration(&duplicate, &snap)
            .expect_err("duplicate slug")
            .code,
        CommercialRefusalCode::ProviderSlugConflict
    );

    let mut cross_branch = register_input(&snap, 2, "beta", ProviderStatus::Draft);
    cross_branch.commercial_branch_id = uuid(installation.as_u128() * 1000 + 1);
    assert_eq!(
        validate_registration(&cross_branch, &snap)
            .expect_err("branch belongs to org 1")
            .code,
        CommercialRefusalCode::Conflict
    );
    assert_eq!(snap.providers.len(), 1, "failed registration writes no row");
}

#[test]
fn one_active_registration_per_org_per_installation() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let existing = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    let second = register_input(&snap, 1, "alpha-two", ProviderStatus::Active);
    assert_eq!(
        validate_registration(&second, &snap)
            .expect_err("org already active")
            .code,
        CommercialRefusalCode::ProviderOrgConflict
    );
    assert_eq!(snap.providers.len(), 1);
    assert_eq!(existing.status, ProviderStatus::Active);
}

#[test]
fn simultaneous_default_change_is_rejected_without_partial_update() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let first = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    let second = push_provider(&mut snap, 2, 2, "beta", ProviderStatus::Active);
    snap.default_provider_id = Some(first.id);
    snap.revision = 2;
    let err = validate_default_change(&snap, 1, Some(second.id))
        .expect_err("stale default change must fail");
    assert_eq!(err.code, CommercialRefusalCode::StaleRevision);
    assert_eq!(err.http_status(), 409);
    assert_eq!(snap.default_provider_id, Some(first.id));
    validate_default_change(&snap, 2, Some(second.id)).expect("current revision");
}

#[test]
fn compute_and_llm_providers_cannot_act_as_seller() {
    assert_eq!(is_upstream_infrastructure_provider("Hetzner"), Some("compute"));
    assert_eq!(is_upstream_infrastructure_provider("OpenAI"), Some("llm"));
    assert_eq!(is_upstream_infrastructure_provider("Digital Ocean"), Some("compute"));
    assert_eq!(is_upstream_infrastructure_provider("Open AI"), Some("llm"));
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let mut org = snap.organizations[0].clone();
    org.slug = "openai".to_string();
    snap.organizations[0] = org;
    let input = register_input(&snap, 1, "partner", ProviderStatus::Draft);
    assert_eq!(
        validate_registration(&input, &snap)
            .expect_err("llm org cannot be seller")
            .code,
        CommercialRefusalCode::UpstreamProviderCannotSell
    );
    let mut snap2 = snapshot(installation);
    let input2 = register_input(&snap2, 1, "digitalocean", ProviderStatus::Draft);
    assert_eq!(
        validate_registration(&input2, &snap2)
            .expect_err("compute slug cannot be seller")
            .code,
        CommercialRefusalCode::UpstreamProviderCannotSell
    );
}

#[test]
fn stale_edit_returns_diff_and_leaves_newer_revision_untouched() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let mut current = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    current.revision = 5;
    current.display_name = "Alpha New".to_string();
    snap.providers[0] = current.clone();
    let input = ProviderUpdateInput {
        expected_revision: 4,
        display_name: Some("Alpha Old".to_string()),
        slug: Some("alpha-old".to_string()),
        status: Some(ProviderStatus::Paused),
        settlement_status: None,
        offers_published: None,
        operating_org_id: None,
        commercial_branch_id: None,
        set_default: None,
        reason: Some("pause".to_string()),
        customer_disposition: None,
    };
    match validate_update(&current, &input, &snap).expect("decision") {
        UpdateDecision::Stale { current_revision, diff, .. } => {
            assert_eq!(current_revision, 5);
            assert!(diff.iter().any(|d| d.field == "display_name"));
            assert!(diff.iter().any(|d| d.field == "status"));
        }
        UpdateDecision::Apply(_) => panic!("expected stale decision"),
    }
    assert_eq!(snap.provider(current.id).map(|p| p.revision), Some(5));
    assert_eq!(snap.provider(current.id).map(|p| p.display_name.as_str()), Some("Alpha New"));
}

#[test]
fn operating_org_change_requires_audited_transfer() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let current = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    let input = ProviderUpdateInput {
        expected_revision: 1,
        display_name: None,
        slug: None,
        status: None,
        settlement_status: None,
        offers_published: None,
        operating_org_id: Some(current.operating_org_id),
        commercial_branch_id: None,
        set_default: None,
        reason: None,
        customer_disposition: None,
    };
    assert_eq!(
        validate_update(&current, &input, &snap)
            .expect_err("ordinary update cannot move provider")
            .code,
        CommercialRefusalCode::OperatingOrgTransferRequired
    );
}

#[test]
fn retire_requires_resolved_customer_disposition_and_reason() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let current = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    let base = ProviderUpdateInput {
        expected_revision: 1,
        display_name: None,
        slug: None,
        status: Some(ProviderStatus::Retired),
        settlement_status: None,
        offers_published: None,
        operating_org_id: None,
        commercial_branch_id: None,
        set_default: None,
        reason: Some("closing".to_string()),
        customer_disposition: None,
    };
    assert_eq!(
        validate_update(&current, &base, &snap)
            .expect_err("missing disposition")
            .code,
        CommercialRefusalCode::RetiredDispositionRequired
    );
    let mut resolved = base;
    resolved.customer_disposition = Some("migrated to beta".to_string());
    let decision = validate_update(&current, &resolved, &snap).expect("valid retire");
    assert!(matches!(decision, UpdateDecision::Apply(_)));

    let pausing_without_reason = ProviderUpdateInput {
        expected_revision: 1,
        display_name: None,
        slug: None,
        status: Some(ProviderStatus::Paused),
        settlement_status: None,
        offers_published: None,
        operating_org_id: None,
        commercial_branch_id: None,
        set_default: None,
        reason: None,
        customer_disposition: None,
    };
    assert_eq!(
        validate_update(&current, &pausing_without_reason, &snap)
            .expect_err("pause requires reason")
            .code,
        CommercialRefusalCode::InvalidInput
    );
}

#[test]
fn verified_host_has_one_active_owner_and_normalization_blocks_hostile_input() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let first = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    let second = push_provider(&mut snap, 2, 2, "beta", ProviderStatus::Active);
    snap.domains.push(DomainRecord {
        provider_id: first.id,
        normalized_host: "shop.example.com".to_string(),
        verified: true,
        revoked: false,
    });
    assert_eq!(
        validate_domain_claim(&snap, second.id, " SHOP.Example.COM. ", true)
            .expect_err("host already verified")
            .code,
        CommercialRefusalCode::DomainConflict
    );
    assert!(normalize_provider_host("https://shop.example.com").is_err());
    assert!(normalize_provider_host("*.example.com").is_err());
    assert!(normalize_provider_host("localhost").is_err());
    assert_eq!(
        normalize_provider_host("Shop.Example.com.").expect("valid"),
        "shop.example.com"
    );
}

#[test]
fn sale_readiness_requires_domain_offer_and_settlement() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let mut provider = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    provider.settlement_status = "unconfigured".to_string();
    let readiness = evaluate_sale_readiness(
        &provider,
        &[],
        "draft",
        1500,
        Some("shop.example.com"),
        false,
    );
    assert!(!readiness.ready);
    assert!(readiness.missing.contains(&CommercialRefusalCode::OfferNotPublished));
    assert!(readiness.missing.contains(&CommercialRefusalCode::DomainUnverified));
    assert!(readiness.missing.contains(&CommercialRefusalCode::SettlementUnconfigured));

    let listed_platform = evaluate_sale_readiness(&provider, &[], "published", 0, None, true);
    assert!(listed_platform.ready);
    assert!(listed_platform.uses_platform_url);

    provider.settlement_status = "configured".to_string();
    let domains = vec![DomainRecord {
        provider_id: provider.id,
        normalized_host: "shop.example.com".to_string(),
        verified: true,
        revoked: false,
    }];
    let custom = evaluate_sale_readiness(
        &provider,
        &domains,
        "published",
        1500,
        Some("shop.example.com"),
        false,
    );
    assert!(custom.ready);
}

#[test]
fn pause_impact_preview_preserves_services_and_invoices() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let provider = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Active);
    let counts = ProviderImpactCounts {
        active_customer_accounts: 2,
        active_service_bindings: 3,
        existing_invoices: 7,
        currency_totals: HashMap::from([("USD".to_string(), "120.00".to_string())]),
    };
    let preview = impact_preview(&provider, "pause", &counts);
    assert!(preview.stops_new_sales);
    assert!(preview.preserves_existing_access);
    assert!(!preview.reassigns_contracts);
    assert_eq!(preview.active_customer_accounts, 2);
    assert_eq!(preview.existing_invoices_preserved, 7);
    assert_eq!(preview.currency_totals.get("USD").map(String::as_str), Some("120.00"));
}

#[test]
fn audit_details_carry_actor_ids_revision_and_reason() {
    let details = audit_details(
        "admin@example.com",
        "provider.pause",
        uuid(1),
        Some(uuid(2)),
        Some(uuid(3)),
        Some(uuid(4)),
        7,
        Some("payment hold"),
    );
    let parsed: serde_json::Value = serde_json::from_str(&details).expect("json");
    let installation = uuid(1).to_string();
    let provider = uuid(2).to_string();
    assert_eq!(parsed["actor"].as_str(), Some("admin@example.com"));
    assert_eq!(parsed["operation"].as_str(), Some("provider.pause"));
    assert_eq!(parsed["installation_id"].as_str(), Some(installation.as_str()));
    assert_eq!(parsed["provider_id"].as_str(), Some(provider.as_str()));
    assert_eq!(parsed["revision"].as_i64(), Some(7));
    assert_eq!(parsed["reason"].as_str(), Some("payment hold"));
}

#[test]
fn activating_provider_and_making_it_default_uses_proposed_status() {
    let installation = uuid(1);
    let mut snap = snapshot(installation);
    let provider = push_provider(&mut snap, 1, 1, "alpha", ProviderStatus::Draft);
    let err = validate_default_change(&snap, 1, Some(provider.id))
        .expect_err("draft cannot become default");
    assert_eq!(err.code, CommercialRefusalCode::InvalidStatusTransition);
    validate_default_change_for_status(&snap, 1, Some(provider.id), Some(ProviderStatus::Active))
        .expect("proposed active status");
    let input = ProviderUpdateInput {
        expected_revision: 1,
        display_name: None,
        slug: None,
        status: Some(ProviderStatus::Active),
        settlement_status: None,
        offers_published: None,
        operating_org_id: None,
        commercial_branch_id: None,
        set_default: Some(true),
        reason: None,
        customer_disposition: None,
    };
    match validate_update(&provider, &input, &snap).expect("valid activation") {
        UpdateDecision::Apply(validated) => {
            assert_eq!(validated.status, ProviderStatus::Active);
            assert_eq!(validated.set_default, Some(true));
        }
        UpdateDecision::Stale { .. } => panic!("unexpected stale decision"),
    }
}
