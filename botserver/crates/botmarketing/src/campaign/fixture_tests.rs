use super::experiment::{
    definition_json, fnv1a_hex, roster_hash, version_for_definition, ExperimentWeights,
};
use super::fixture::{fixture_id, FIXTURE_VERSION, SAMPLE_BRANCH_ID};

#[test]
fn fixture_ids_are_deterministic_branch_scoped_and_match_the_js_planner() {
    let first = fixture_id(SAMPLE_BRANCH_ID, "list:newsletter");
    assert_eq!(
        first,
        fixture_id(SAMPLE_BRANCH_ID, "list:newsletter")
    );
    assert_ne!(first, fixture_id(uuid::Uuid::new_v4(), "list:newsletter"));
    assert_eq!(first.to_string(), "001f0b79-f888-5fd0-b294-4f083d98e2b5");
    assert!(FIXTURE_VERSION.starts_with("campaigns-mvp"));
}

#[test]
fn fixture_ab_plan_matches_the_browser_version_and_roster_hash() {
    let branch = SAMPLE_BRANCH_ID;
    let list_id = fixture_id(branch, "list:newsletter").to_string();
    let weights = ExperimentWeights { a: 45.0, b: 45.0, holdout: 10.0 };
    let subject_a = "Your sample invite";
    let body_a = "<p>Hello {{first_name}}, join our fictional launch.</p>";
    let subject_b = "A different sample invite";
    let body_b = "<p>Hi {{first_name}}, here is another fictional launch note.</p>";
    let definition = definition_json(
        &list_id, weights, subject_a, body_a, subject_b, body_b,
        "external-conversion", 72.0,
    );
    assert!(definition.starts_with("{\"list\":\"001f0b79"));
    assert_eq!(
        version_for_definition(
            &list_id, weights, subject_a, body_a, subject_b, body_b,
            "external-conversion", 72.0,
        ),
        "va6eb5071"
    );
    let ids: Vec<uuid::Uuid> = (1..=12)
        .map(|index| fixture_id(branch, &format!("contact:{index:02}")))
        .collect();
    assert_eq!(roster_hash(&ids), "b2e8e343");
    assert_eq!(fnv1a_hex(""), "v811c9dc5");
}
