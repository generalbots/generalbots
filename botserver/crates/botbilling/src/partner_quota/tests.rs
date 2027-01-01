use serde_json::json;
use uuid::Uuid;

use super::*;

fn fixture() -> PartnerQuotaFixture {
    PartnerQuotaFixture::deterministic()
}

#[test]
fn two_providers_with_different_limits_for_the_same_tier_resolve_separately() {
    let fx = fixture();
    let mut registry = PartnerPlanRegistry::new();
    let report = seed_partner_quota_fixture(&mut registry, &fx).expect("fixture seeds");
    assert_eq!(report.revisions_published, 2);
    assert_eq!(report.pins_created, 2);
    let a = registry
        .resolve(&fx.contract_a_request(None))
        .expect("provider a contract resolves");
    let b = registry
        .resolve(&fx.contract_b_request(None))
        .expect("provider b contract resolves");
    assert_eq!(a.limits().bots, crate::LimitValue::Limited(5));
    assert_eq!(b.limits().bots, crate::LimitValue::Limited(8));
    assert_eq!(a.provider_org_id, Some(fx.provider_a_org_id));
    assert_eq!(b.provider_org_id, Some(fx.provider_b_org_id));
    assert_eq!(a.source, QuotaPolicySource::ActiveContractPinned);
    assert_eq!(b.source, QuotaPolicySource::ActiveContractPinned);
}

#[test]
fn resolved_pinned_policy_exposes_storage_and_llm_runtime_limits() {
    let fx = fixture();
    let mut registry = PartnerPlanRegistry::new();
    seed_partner_quota_fixture(&mut registry, &fx).expect("fixture seeds");
    let a = registry
        .resolve(&fx.contract_a_request(None))
        .expect("provider a resolves");
    let b = registry
        .resolve(&fx.contract_b_request(None))
        .expect("provider b resolves");
    assert_eq!(
        a.storage_limit(),
        crate::LimitValue::Limited(5 * 1024 * 1024 * 1024)
    );
    assert_eq!(
        b.storage_limit(),
        crate::LimitValue::Limited(10 * 1024 * 1024 * 1024)
    );
    let allowance_a = a.llm_allowance();
    assert_eq!(allowance_a.tokens_per_day, crate::LimitValue::Limited(100_000));
    assert_eq!(allowance_a.tokens_per_month, crate::LimitValue::Limited(2_000_000));
    assert_eq!(allowance_a.spend_micros_per_day, crate::LimitValue::Limited(1_000_000));
    assert_eq!(allowance_a.spend_micros_per_month, crate::LimitValue::Limited(10_000_000));
    let allowance_b = b.llm_allowance();
    assert_eq!(allowance_b.tokens_per_day, crate::LimitValue::Limited(200_000));
    // The partner plan id is the immutable offer-revision key used by the
    // storage and LLM ledgers.
    assert_eq!(a.plan_id, encode_partner_plan_key(fx.offer_a_id, 1));
    assert_eq!(b.plan_id, encode_partner_plan_key(fx.offer_b_id, 1));
}

#[test]
fn partner_policy_above_platform_ceiling_is_rejected_unless_operator_tier_allows() {
    let fx = fixture();
    let over = fixture_policy_over_ceiling();
    let rejected = build_offer_snapshot(
        fx.provider_a_org_id,
        fx.provider_a_branch_id,
        fx.offer_a_id,
        1,
        "growth",
        over.clone(),
        None,
        Some(fx.now),
    );
    assert!(matches!(
        rejected,
        Err(PartnerQuotaError::CeilingExceeded {
            field: "bots",
            ..
        })
    ));
    let approval = OperatorOverride {
        approved_by: "platform-admin@example.test".to_string(),
        reason: "approved enterprise launch".to_string(),
        tier: "enterprise".to_string(),
        approved_at: fx.now,
    };
    // An override still has a finite ceiling. The original fixture exceeds
    // even enterprise concurrency, so it must remain invalid with approval.
    let excessive = build_offer_snapshot(
        fx.provider_a_org_id, fx.provider_a_branch_id, fx.offer_a_id, 1,
        "growth", over.clone(), Some(approval.clone()), Some(fx.now),
    );
    assert!(matches!(excessive, Err(PartnerQuotaError::CeilingExceeded {
        field: "concurrency", ..
    })));
    let mut over = over;
    over.concurrency = PlatformCeilings::enterprise().concurrency;
    let approved = build_offer_snapshot(
        fx.provider_a_org_id,
        fx.provider_a_branch_id,
        fx.offer_a_id,
        1,
        "growth",
        over,
        Some(approval),
        Some(fx.now),
    );
    assert!(approved.is_ok());
}

#[test]
fn self_service_requirements_cannot_embed_an_operator_override() {
    let fx = fixture();
    let requirements = json!({
        "provider_org_id": fx.provider_a_org_id,
        "quota_policy": fixture_policy_a(),
        "operator_override": {
            "approved_by": "partner",
            "reason": "self approved",
            "tier": "enterprise",
            "approved_at": "2026-12-20T12:00:00Z"
        }
    });
    let prepared = prepare_offer_requirements(
        &requirements,
        fx.provider_a_org_id,
        fx.provider_a_branch_id,
        None,
    );
    assert!(matches!(
        prepared,
        Err(PartnerQuotaError::InvalidOperatorOverride(_))
    ));
    let cross_provider = prepare_offer_requirements(
        &json!({ "quota_policy": fixture_policy_a() }),
        fx.provider_b_org_id,
        fx.provider_b_branch_id,
        None,
    );
    assert!(cross_provider.is_ok());
    let mismatched = prepare_offer_requirements(
        &json!({
            "provider_org_id": fx.provider_a_org_id,
            "quota_policy": fixture_policy_a()
        }),
        fx.provider_b_org_id,
        fx.provider_b_branch_id,
        None,
    );
    assert!(matches!(
        mismatched,
        Err(PartnerQuotaError::CrossProviderPolicy { .. })
    ));
}

#[test]
fn requirements_are_sealed_round_trip_and_tampering_is_rejected() {
    let fx = fixture();
    let prepared = prepare_offer_requirements(
        &json!({ "quota_policy": fixture_policy_a(), "feature": "chat" }),
        fx.provider_a_org_id,
        fx.provider_a_branch_id,
        None,
    )
    .expect("policy prepared");
    let snapshot = snapshot_from_requirements(
        fx.provider_a_org_id,
        fx.provider_a_branch_id,
        fx.offer_a_id,
        "growth",
        1,
        Some(fx.now),
        &prepared.requirements,
    )
    .expect("snapshot parses");
    let snapshot = snapshot.expect("policy present");
    assert_eq!(snapshot.policy_sha256, prepared.quota.expect("quota").policy_sha256);

    let mut tampered = prepared.requirements.clone();
    tampered["quota_policy"]["bots"] = json!(999);
    let result = snapshot_from_requirements(
        fx.provider_a_org_id,
        fx.provider_a_branch_id,
        fx.offer_a_id,
        "growth",
        1,
        Some(fx.now),
        &tampered,
    );
    assert_eq!(result, Err(PartnerQuotaError::SnapshotHashMismatch));
}

#[test]
fn revision_pinning_keeps_old_customers_on_old_limits() {
    let fx = fixture();
    let mut registry = PartnerPlanRegistry::new();
    let rev1 = fixture_contract_a_snapshot(&fx).expect("rev1");
    registry.publish_revision(rev1.clone()).expect("publish rev1");
    let scope = fx.contract_a_scope();
    assert_eq!(
        registry.pin_contract_snapshot(&scope, &rev1),
        Ok(PinOutcome::Pinned)
    );
    let mut rev2_policy = fixture_policy_a();
    rev2_policy.bots = crate::LimitValue::Limited(9);
    let rev2 = build_offer_snapshot(
        fx.provider_a_org_id,
        fx.provider_a_branch_id,
        fx.offer_a_id,
        2,
        "growth",
        rev2_policy,
        None,
        Some(fx.now),
    )
    .expect("rev2");
    registry.publish_revision(rev2.clone()).expect("publish rev2");

    let old_customer = registry
        .resolve(&fx.contract_a_request(None))
        .expect("pinned old contract resolves");
    assert_eq!(old_customer.limits().bots, crate::LimitValue::Limited(5));
    assert_eq!(old_customer.offer_revision, Some(1));

    let new_contract = Uuid::from_u128(0x4655_0399);
    let new_scope = ContractQuotaScope {
        contract_id: new_contract,
        provider_org_id: fx.provider_a_org_id,
        provider_branch_id: fx.provider_a_branch_id,
        customer_org_id: fx.customer_org_id,
        customer_branch_id: Some(fx.customer_branch_id),
    };
    registry
        .pin_contract_snapshot(&new_scope, &rev2)
        .expect("pin new contract");
    let request = QuotaResolutionRequest {
        customer_org_id: fx.customer_org_id,
        customer_branch_id: Some(fx.customer_branch_id),
        provider_org_id: Some(fx.provider_a_org_id),
        platform_plan_id: None,
        contract: Some(ContractQuotaInput {
            contract_id: new_contract,
            provider_org_id: Some(fx.provider_a_org_id),
            provider_branch_id: Some(fx.provider_a_branch_id),
            customer_org_id: fx.customer_org_id,
            customer_branch_id: Some(fx.customer_branch_id),
            plan_key: Some(encode_partner_plan_key(fx.offer_a_id, 2)),
            pinned_snapshot: None,
            offer_reference: None,
        }),
    };
    let new_customer = registry.resolve(&request).expect("new contract resolves");
    assert_eq!(new_customer.limits().bots, crate::LimitValue::Limited(9));
    assert_eq!(new_customer.offer_revision, Some(2));
}

#[test]
fn unknown_plan_fails_closed() {
    let fx = fixture();
    let registry = PartnerPlanRegistry::new();
    let request = QuotaResolutionRequest {
        customer_org_id: fx.customer_org_id,
        customer_branch_id: Some(fx.customer_branch_id),
        provider_org_id: None,
        platform_plan_id: None,
        contract: Some(ContractQuotaInput {
            contract_id: fx.contract_a_id,
            provider_org_id: None,
            provider_branch_id: None,
            customer_org_id: fx.customer_org_id,
            customer_branch_id: Some(fx.customer_branch_id),
            plan_key: Some("mystery-tier".to_string()),
            pinned_snapshot: None,
            offer_reference: None,
        }),
    };
    assert!(matches!(
        registry.resolve(&request),
        Err(PartnerQuotaError::UnknownPlan(_))
    ));
    let partner_key_request = QuotaResolutionRequest {
        customer_org_id: fx.customer_org_id,
        customer_branch_id: Some(fx.customer_branch_id),
        provider_org_id: None,
        platform_plan_id: None,
        contract: Some(ContractQuotaInput {
            contract_id: fx.contract_a_id,
            provider_org_id: None,
            provider_branch_id: None,
            customer_org_id: fx.customer_org_id,
            customer_branch_id: Some(fx.customer_branch_id),
            plan_key: Some(encode_partner_plan_key(fx.offer_a_id, 1)),
            pinned_snapshot: None,
            offer_reference: None,
        }),
    };
    assert!(matches!(
        registry.resolve(&partner_key_request),
        Err(PartnerQuotaError::PinnedSnapshotMissing(_))
    ));
}

#[test]
fn cross_provider_policy_misuse_is_rejected() {
    let fx = fixture();
    let mut registry = PartnerPlanRegistry::new();
    let snapshot_a = fixture_contract_a_snapshot(&fx).expect("snapshot a");
    registry.publish_revision(snapshot_a.clone()).expect("publish");
    let cross_pin = registry.pin_contract_snapshot(&fx.contract_b_scope(), &snapshot_a);
    assert!(matches!(
        cross_pin,
        Err(PartnerQuotaError::CrossProviderPolicy { .. })
    ));
    let cross_request = QuotaResolutionRequest {
        customer_org_id: fx.customer_org_id,
        customer_branch_id: Some(fx.customer_branch_id),
        provider_org_id: Some(fx.provider_b_org_id),
        platform_plan_id: None,
        contract: Some(ContractQuotaInput {
            contract_id: fx.contract_a_id,
            provider_org_id: Some(fx.provider_a_org_id),
            provider_branch_id: Some(fx.provider_a_branch_id),
            customer_org_id: fx.customer_org_id,
            customer_branch_id: Some(fx.customer_branch_id),
            plan_key: None,
            pinned_snapshot: Some(snapshot_a),
            offer_reference: None,
        }),
    };
    assert!(matches!(
        registry.resolve(&cross_request),
        Err(PartnerQuotaError::CrossProviderPolicy { .. })
    ));
}

#[test]
fn platform_free_standard_private_continue_through_the_same_resolver() {
    let registry = PartnerPlanRegistry::new();
    let free = registry
        .resolve(&QuotaResolutionRequest {
            customer_org_id: Uuid::from_u128(1),
            customer_branch_id: None,
            provider_org_id: None,
            platform_plan_id: Some("free".to_string()),
            contract: None,
        })
        .expect("free resolves");
    assert_eq!(free.source, QuotaPolicySource::PlatformDefaultPlan);
    assert_eq!(free.limits().messages_per_day, crate::LimitValue::Limited(10));
    let shared = registry
        .resolve(&QuotaResolutionRequest {
            customer_org_id: Uuid::from_u128(1),
            customer_branch_id: None,
            provider_org_id: None,
            platform_plan_id: Some("Standard".to_string()),
            contract: None,
        })
        .expect("standard resolves");
    assert_eq!(shared.plan_id, "shared");
    assert_eq!(
        shared.limits().storage_bytes,
        crate::LimitValue::Limited(50 * 1024 * 1024 * 1024)
    );
    let private = registry
        .resolve(&QuotaResolutionRequest {
            customer_org_id: Uuid::from_u128(1),
            customer_branch_id: None,
            provider_org_id: None,
            platform_plan_id: Some("private-cloud".to_string()),
            contract: None,
        })
        .expect("private resolves");
    assert_eq!(private.limits().messages_per_day, crate::LimitValue::Unlimited);
}

#[test]
fn fixture_seed_is_idempotent_and_tenant_branch_scoped() {
    let fx = fixture();
    let mut registry = PartnerPlanRegistry::new();
    let first = seed_partner_quota_fixture(&mut registry, &fx).expect("first seed");
    let second = seed_partner_quota_fixture(&mut registry, &fx).expect("second seed");
    assert_eq!(first.revisions_published, 2);
    assert_eq!(first.pins_created, 2);
    assert_eq!(second.revisions_published, 0);
    assert_eq!(second.revisions_skipped, 2);
    assert_eq!(second.pins_created, 0);
    assert_eq!(second.pins_skipped, 2);
    let a = registry
        .contract_snapshot(fx.contract_a_id)
        .expect("contract a pin");
    let b = registry
        .contract_snapshot(fx.contract_b_id)
        .expect("contract b pin");
    assert_eq!(a.provider_org_id, fx.provider_a_org_id);
    assert_eq!(a.provider_branch_id, fx.provider_a_branch_id);
    assert_eq!(b.provider_org_id, fx.provider_b_org_id);
    assert_eq!(b.provider_branch_id, fx.provider_b_branch_id);
    assert_eq!(a.published_at, Some(fx.now));
}

#[test]
fn policy_schema_rejects_invalid_timezone_and_schema_version() {
    let mut policy = fixture_policy_a();
    policy.reset.timezone = "../bad".to_string();
    assert!(matches!(
        policy.validate(),
        Err(PartnerQuotaError::InvalidTimezone(_))
    ));
    policy.reset.timezone = "UTC".to_string();
    policy.schema_version = 99;
    assert!(matches!(
        policy.validate(),
        Err(PartnerQuotaError::InvalidSchemaVersion { .. })
    ));
}

#[test]
fn customer_scope_stays_bound_across_pin_retries_and_resolution() {
    let fx = fixture();
    let mut registry = PartnerPlanRegistry::new();
    seed_partner_quota_fixture(&mut registry, &fx).expect("fixture");
    let snapshot = fixture_contract_a_snapshot(&fx).expect("valid fixture");
    for (org, branch) in [
        (fx.provider_b_org_id, Some(fx.customer_branch_id)),
        (fx.customer_org_id, Some(fx.provider_b_branch_id)),
        (fx.customer_org_id, None),
    ] {
        let mut wrong = fx.contract_a_scope();
        wrong.customer_org_id = org;
        wrong.customer_branch_id = branch;
        assert!(matches!(registry.pin_contract_snapshot(&wrong, &snapshot),
            Err(PartnerQuotaError::ContractScopeMismatch)));
        let mut request = fx.contract_a_request(None);
        request.customer_org_id = org;
        request.customer_branch_id = branch;
        if let Some(contract) = request.contract.as_mut() {
            contract.customer_org_id = org;
            contract.customer_branch_id = branch;
        }
        assert!(matches!(registry.resolve(&request),
            Err(PartnerQuotaError::ContractScopeMismatch)));
    }
    assert!(registry.resolve(&fx.contract_a_request(None)).is_ok());
}
