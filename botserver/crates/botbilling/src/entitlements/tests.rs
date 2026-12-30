use super::*;
use crate::default_product_config;
use crate::LimitValue;

#[test]
fn explicit_plan_key_cannot_be_spoofed_by_description_or_amount() {
    assert_eq!(
        resolve_plan_key_for_contract(Some("free"), Some("Private Cloud Standard shared"), 999_999),
        Ok("free".to_string())
    );
    assert_eq!(
        resolve_plan_key_for_contract(Some("Standard"), Some("Free Plan"), 0),
        Ok("shared".to_string())
    );
    assert_eq!(
        resolve_plan_key_for_contract(Some("private_cloud"), None, 1),
        Ok("private-cloud".to_string())
    );
    assert_eq!(
        resolve_plan_key_for_contract(Some("shared"), Some("GBO Free Service"), 0),
        Ok("shared".to_string())
    );
}

#[test]
fn unknown_and_missing_plan_keys_are_rejected() {
    assert_eq!(
        resolve_plan_key_for_contract(Some("enterprise"), None, 999),
        Err(PlanIdentityError::UnknownPlanKey("enterprise".to_string()))
    );
    assert_eq!(
        resolve_plan_key_for_contract(None, None, 399),
        Err(PlanIdentityError::MissingPlanKey)
    );
    assert_eq!(
        resolve_plan_key_for_contract(Some("  "), Some("Free Plan"), 0),
        Err(PlanIdentityError::MissingPlanKey)
    );
    assert_eq!(
        resolve_plan_key_for_contract(None, Some("Free Plan"), 0),
        Err(PlanIdentityError::MissingPlanKey)
    );
    assert_eq!(
        resolve_plan_key_for_contract(None, Some("Shared Private bundle"), 0),
        Err(PlanIdentityError::MissingPlanKey)
    );
    assert_eq!(
        resolve_plan_key_for_contract(None, Some("Mystery contract"), 399),
        Err(PlanIdentityError::MissingPlanKey)
    );
    assert_eq!(PlanIdentityError::MissingPlanKey.reason_key(), "missing_plan_key");
    assert_eq!(
        PlanIdentityError::UnknownPlanKey("enterprise".to_string()).reason_key(),
        "unknown_plan_key"
    );
}

#[test]
fn overage_excess_only_flags_strictly_above_finite_limits() {
    assert_eq!(overage_excess(LimitValue::Limited(1), 0), None);
    assert_eq!(overage_excess(LimitValue::Limited(1), 1), None);
    assert_eq!(overage_excess(LimitValue::Limited(1), 3), Some(2));
    assert_eq!(overage_excess(LimitValue::Unlimited, u64::MAX), None);
}

#[test]
fn every_resource_key_is_unique_and_mapped() {
    let mut keys: Vec<&str> = EntitlementResource::ALL
        .iter()
        .map(|resource| resource.key())
        .collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), EntitlementResource::ALL.len());
}

#[test]
fn catalog_limits_match_default_product_config_for_every_resource() {
    let free = default_product_config();
    let limits = &free.plans.get("free").expect("free catalog").limits;
    assert_eq!(
        limit_for_resource("free", EntitlementResource::Bots),
        Ok(limits.bots)
    );
    assert_eq!(
        limit_for_resource("free", EntitlementResource::Users),
        Ok(limits.users)
    );
    assert_eq!(
        limit_for_resource("free", EntitlementResource::Workspaces),
        Ok(limits.bots)
    );
    assert_eq!(
        limit_for_resource("free", EntitlementResource::Apps),
        Ok(limits.apps)
    );
    assert_eq!(
        limit_for_resource("free", EntitlementResource::KbDocuments),
        Ok(limits.kb_documents)
    );
    let shared = &free.plans.get("shared").expect("shared catalog").limits;
    assert_eq!(
        limit_for_resource("shared", EntitlementResource::Bots),
        Ok(shared.bots)
    );
    assert_eq!(
        limit_for_resource("shared", EntitlementResource::Users),
        Ok(shared.users)
    );
    assert_eq!(
        limit_for_resource("shared", EntitlementResource::Workspaces),
        Ok(shared.bots)
    );
    assert_eq!(
        limit_for_resource("shared", EntitlementResource::Apps),
        Ok(shared.apps)
    );
    assert_eq!(
        limit_for_resource("shared", EntitlementResource::KbDocuments),
        Ok(shared.kb_documents)
    );
}

#[test]
fn limits_block_last_slot_and_pending_reservations() {
    let free =
        evaluate_entitlement("free", EntitlementResource::Bots, 0, 0).expect("free decision");
    assert!(free.allowed);
    assert_eq!(free.remaining, Some(1));

    let last_slot =
        evaluate_entitlement("free", EntitlementResource::Bots, 0, 1).expect("pending decision");
    assert!(!last_slot.allowed);
    assert!(last_slot.at_limit());
    assert_eq!(last_slot.remaining, Some(0));

    let over_limit =
        evaluate_entitlement("free", EntitlementResource::Bots, 3, 2).expect("over-limit decision");
    assert!(!over_limit.allowed);
    assert_eq!(over_limit.remaining, Some(0));

    let standard =
        evaluate_entitlement("shared", EntitlementResource::Users, 4, 0).expect("standard decision");
    assert!(standard.allowed);
    assert_eq!(standard.limit, Some(5));

    let unlimited = evaluate_entitlement("private-cloud", EntitlementResource::Bots, 99, 99)
        .expect("unlimited decision");
    assert!(unlimited.allowed);
    assert_eq!(unlimited.limit, None);
}

#[test]
fn denied_decision_carries_actionable_upgrade_message() {
    let decision =
        evaluate_entitlement("free", EntitlementResource::Bots, 1, 0).expect("decision");
    assert!(!decision.allowed);
    let message = actionable_upgrade_message(&decision);
    assert!(message.contains("free"));
    assert!(message.contains("1 bots"));
    assert!(message.contains(UPGRADE_URL));
    let error = EntitlementError::LimitExceeded(decision);
    assert!(error.to_string().contains("Upgrade to Standard"));
}

#[test]
fn workspace_and_app_and_kb_limits_are_enforced_in_memory() {
    assert!(
        !evaluate_entitlement("free", EntitlementResource::Workspaces, 1, 0)
            .expect("workspace decision")
            .allowed
    );
    assert!(
        evaluate_entitlement("free", EntitlementResource::Apps, 100, 0)
            .expect("free apps are unlimited")
            .allowed
    );
    assert!(
        !evaluate_entitlement("shared", EntitlementResource::Apps, 5, 0)
            .expect("shared apps decision")
            .allowed
    );
    assert!(
        !evaluate_entitlement("free", EntitlementResource::KbDocuments, 10, 0)
            .expect("kb decision")
            .allowed
    );
}

#[test]
fn pinned_limits_count_reservations_without_reinterpreting_the_partner_key() {
    let key = "partner-fixture";
    for resource in [
        EntitlementResource::Bots, EntitlementResource::Users,
        EntitlementResource::Workspaces, EntitlementResource::Apps,
        EntitlementResource::KbDocuments,
    ] {
        let evaluate = |max| evaluate_entitlement_with_limit(
            key, resource, 1, 1, LimitValue::Limited(max),
        );
        let full = evaluate(2);
        assert_eq!(full.plan_id, key);
        assert!(full.at_limit());
        assert_eq!(full.remaining, Some(0));
        let available = evaluate(3);
        assert!(available.allowed);
        assert_eq!(available.remaining, Some(1));
    }
}
