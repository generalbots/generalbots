use botbilling::partner_quota::{
    fixture_policy_a, fixture_policy_over_ceiling, OfferRevisionReference, PinOutcome,
    QuotaResolutionRequest,
};
use serde_json::json;

use super::*;

#[test]
fn publish_validation_seals_policy_and_rejects_ceiling_and_scope_abuse() {
    let fixture = provider_partner_plan_fixture();
    let valid = json!({
        "provider_org_id": fixture.provider_a_org_id,
        "provider_branch_id": fixture.provider_a_branch_id,
        "quota_policy": fixture_policy_a(),
    });
    let prepared = prepare_provider_offer_requirements(
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        &valid,
    )
    .expect("valid partner policy");
    let quota = prepared.quota.expect("quota present");
    assert_eq!(quota.policy.bots, botbilling::LimitValue::Limited(5));
    assert_eq!(
        prepared.requirements["quota_policy_sha256"],
        json!(quota.policy_sha256)
    );

    let over = json!({ "quota_policy": fixture_policy_over_ceiling() });
    let error = prepare_provider_offer_requirements(
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        &over,
    );
    assert!(matches!(error, Err(crate::provider_workspace::model::ProviderError::InvalidInput(_))));

    let cross = prepare_provider_offer_requirements(
        fixture.provider_b_org_id,
        fixture.provider_b_branch_id,
        &valid,
    );
    assert!(matches!(cross, Err(crate::provider_workspace::model::ProviderError::Forbidden)));

    let self_override = json!({
        "quota_policy": fixture_policy_a(),
        "operator_override": {
            "approved_by": "partner",
            "reason": "self approved",
            "tier": "enterprise",
            "approved_at": "2026-12-20T12:00:00Z"
        }
    });
    let error = prepare_provider_offer_requirements(
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        &self_override,
    );
    assert!(matches!(error, Err(crate::provider_workspace::model::ProviderError::InvalidInput(_))));
}

#[test]
fn offer_payload_reports_valid_and_tampered_revisions() {
    let fixture = provider_partner_plan_fixture();
    let prepared = prepare_provider_offer_requirements(
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        &json!({ "quota_policy": fixture_policy_a() }),
    )
    .expect("policy prepared");
    let payload = offer_quota_payload(
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        fixture.offer_a_id,
        "growth",
        1,
        Some(fixture.now),
        &prepared.requirements,
    );
    assert_eq!(payload["present"], json!(true));
    assert_eq!(payload["valid"], json!(true));
    assert_eq!(payload["policy"]["bots"], json!(5));

    let mut tampered = prepared.requirements.clone();
    tampered["quota_policy"]["bots"] = json!(500);
    let payload = offer_quota_payload(
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        fixture.offer_a_id,
        "growth",
        1,
        Some(fixture.now),
        &tampered,
    );
    assert_eq!(payload["valid"], json!(false));
}

#[test]
fn activation_pins_revision_without_allowing_cross_provider_or_retroactive_change() {
    let fixture = provider_partner_plan_fixture();
    let (mut registry, _) = seeded_provider_partner_plan_registry().expect("fixture seeds");
    let scope = fixture.contract_a_scope();
    let second = pin_contract_from_registry(
        &mut registry,
        &scope,
        fixture.provider_a_org_id,
        fixture.offer_a_id,
        1,
    )
    .expect("idempotent activation");
    assert_eq!(second, PinOutcome::AlreadyPinned);

    let wrong_provider = pin_contract_from_registry(
        &mut registry,
        &scope,
        fixture.provider_b_org_id,
        fixture.offer_b_id,
        1,
    );
    assert!(matches!(
        wrong_provider,
        Err(crate::provider_workspace::model::ProviderError::Forbidden)
    ));

    // Revision 2 changes limits but the pinned contract keeps revision 1.
    let rev2 = botbilling::partner_quota::build_offer_snapshot(
        fixture.provider_a_org_id,
        fixture.provider_a_branch_id,
        fixture.offer_a_id,
        2,
        "growth",
        botbilling::partner_quota::fixture_policy_b(),
        None,
        Some(fixture.now),
    )
    .expect("rev2 snapshot");
    registry.publish_revision(rev2).expect("rev2 publish");
    let request = QuotaResolutionRequest {
        customer_org_id: fixture.customer_org_id,
        customer_branch_id: Some(fixture.customer_branch_id),
        provider_org_id: Some(fixture.provider_a_org_id),
        platform_plan_id: None,
        contract: Some(botbilling::partner_quota::ContractQuotaInput {
            contract_id: fixture.contract_a_id,
            provider_org_id: Some(fixture.provider_a_org_id),
            provider_branch_id: Some(fixture.provider_a_branch_id),
            customer_org_id: fixture.customer_org_id,
            customer_branch_id: Some(fixture.customer_branch_id),
            plan_key: None,
            pinned_snapshot: None,
            offer_reference: Some(OfferRevisionReference {
                provider_org_id: fixture.provider_a_org_id,
                provider_branch_id: Some(fixture.provider_a_branch_id),
                offer_id: fixture.offer_a_id,
                plan: "growth".to_string(),
                revision: 2,
            }),
        }),
    };
    assert!(matches!(
        registry.resolve(&request),
        Err(botbilling::partner_quota::PartnerQuotaError::AmbiguousPolicy(_))
    ));

    // The contract's pinned snapshot wins when no conflicting offer reference
    // is supplied, even after a newer revision has been published.
    let mut pinned_request = request;
    pinned_request.contract.as_mut().expect("contract").offer_reference = None;
    let resolved = registry.resolve(&pinned_request).expect("pinned revision resolves");
    assert_eq!(resolved.offer_revision, Some(1));
    assert_eq!(resolved.limits().bots, botbilling::LimitValue::Limited(5));
}

#[test]
fn provider_fixture_seed_is_idempotent() {
    let mut registry = botbilling::partner_quota::PartnerPlanRegistry::new();
    let first = seed_provider_partner_plan_registry(&mut registry).expect("seed");
    let second = seed_provider_partner_plan_registry(&mut registry).expect("reseed");
    assert_eq!(first.revisions_published, 2);
    assert_eq!(first.pins_created, 2);
    assert_eq!(second.revisions_published, 0);
    assert_eq!(second.revisions_skipped, 2);
    assert_eq!(second.pins_skipped, 2);
}
