//! Port of `3372_consent_binding_test.js`.

use super::read_repo;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsentTarget {
    pub key: String,
    pub objective_id: String,
    pub key_result_id: String,
}

pub fn target_key(objective_id: &str, key_result_id: &str) -> String {
    format!("{objective_id}::{key_result_id}")
}

pub fn consent_target(objective_id: &str, key_result_id: &str) -> Option<ConsentTarget> {
    if objective_id.is_empty() || key_result_id.is_empty() {
        return None;
    }
    Some(ConsentTarget {
        key: target_key(objective_id, key_result_id),
        objective_id: objective_id.to_string(),
        key_result_id: key_result_id.to_string(),
    })
}

pub fn consent_matches(target: Option<&ConsentTarget>, current: Option<&ConsentTarget>) -> bool {
    match (target, current) {
        (Some(left), Some(right)) => left == right,
        _ => false,
    }
}

#[test]
fn consent_is_bound_to_exact_objective_and_key_result() {
    let draft_a = consent_target("obj-a", "kr-a");
    let draft_b = consent_target("obj-b", "kr-b");
    assert!(draft_a.is_some() && draft_b.is_some(), "a complete pair has a consent target");
    let (a_target, b_target) = match (draft_a.as_ref(), draft_b.as_ref()) {
        (Some(a), Some(b)) => (a, b),
        _ => return,
    };
    assert_ne!(a_target.key, b_target.key, "two key results have distinct consent keys");
    assert_eq!(a_target.key, "obj-a::kr-a", "the key names both ids");

    assert!(consent_matches(Some(a_target), Some(a_target)), "the same target approves");
    assert!(!consent_matches(Some(a_target), Some(b_target)), "A never approves under B");
    assert!(!consent_matches(Some(b_target), Some(a_target)), "B never approves under A");
    assert!(!consent_matches(Some(a_target), None), "a cleared selection has no consent");
    assert!(!consent_matches(None, Some(a_target)), "a consent without a target never approves");

    let partial = consent_target("obj-a", "");
    assert!(partial.is_none(), "a missing key result cannot hold a consent");
    let null_objective = consent_target("", "kr-a");
    assert!(null_objective.is_none(), "a missing objective cannot hold a consent");

    let sibling = match consent_target("obj-a", "kr-a2") {
        Some(target) => target,
        None => return,
    };
    assert_ne!(sibling.key, a_target.key, "sibling key results are distinct");
    assert!(
        !consent_matches(Some(a_target), Some(&sibling)),
        "a draft for A is not actionable for A's sibling"
    );
}

#[test]
fn wizard_stores_drafts_per_target_and_guards_stale_approval() {
    let source = read_repo("botui/ui/suite/goals/modules/15_autotask_wizard.js");
    assert!(!source.is_empty(), "wizard module readable");
    assert!(source.contains("drafts.set(target.key"), "drafts are stored per target, not form position");
    assert!(
        source.contains("data-target-objective") && source.contains("data-target-kr"),
        "the mounted consent names its target"
    );
    assert!(
        source.contains("event.stopPropagation()") && source.contains("goals-autotask-target-changed"),
        "a stale card is stopped before its approve handler runs"
    );
    let model = read_repo("botui/ui/suite/goals/modules/15a_autotask_consent.js");
    assert!(model.contains("function consentTarget") && model.contains("function consentMatches"));
}
