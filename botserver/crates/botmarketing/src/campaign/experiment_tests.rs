use super::experiment::*;
use axum::http::StatusCode;
use serde_json::json;
use uuid::Uuid;

fn ids(count: usize) -> Vec<Uuid> {
    (0..count)
        .map(|index| Uuid::from_u128(index as u128 + 1))
        .collect()
}

fn weights() -> ExperimentWeights {
    ExperimentWeights {
        a: 45.0,
        b: 45.0,
        holdout: 10.0,
    }
}

#[test]
fn definition_version_is_stable_and_reacts_to_content() {
    let first = version_for_definition(
        "list-1",
        weights(),
        "Hello",
        "Body A",
        "Hello B",
        "Body B",
        "external-conversion",
        72.0,
    );
    let again = version_for_definition(
        "list-1",
        weights(),
        "Hello",
        "Body A",
        "Hello B",
        "Body B",
        "external-conversion",
        72.0,
    );
    assert_eq!(first, again);
    assert!(first.starts_with('v'));
    assert_eq!(first.len(), 9);
    let changed = version_for_definition(
        "list-2",
        weights(),
        "Hello",
        "Body A",
        "Hello B",
        "Body B",
        "external-conversion",
        72.0,
    );
    assert_ne!(first, changed);
}

#[test]
fn allocation_is_deterministic_order_independent_and_exact() {
    let all = ids(1_000);
    let (groups, counts) = assign_ids("v1234abcd", weights(), &all);
    assert_eq!(counts.a, 450);
    assert_eq!(counts.b, 450);
    assert_eq!(counts.holdout, 100);
    assert_eq!(groups.len(), 1_000);

    let mut reversed = all.clone();
    reversed.reverse();
    reversed.extend(all.iter().take(20));
    let (again, again_counts) = assign_ids("v1234abcd", weights(), &reversed);
    assert_eq!(counts, again_counts);
    assert_eq!(groups, again);
}

#[test]
fn roster_hash_matches_deduped_sorted_ids() {
    let mut list = ids(4);
    list.push(list[1]);
    let direct = roster_hash(&list);
    list.reverse();
    assert_eq!(direct, roster_hash(&list));
    assert_eq!(direct.len(), 8);
}

#[test]
fn plan_requires_reviewed_version_weights_and_variant_b() {
    let valid = json!({
        "enabled": true,
        "version": "v1234abcd",
        "reviewed_version": "v1234abcd",
        "roster_hash": "deadbeef",
        "weights": { "a": 45, "b": 45, "holdout": 10 },
        "variant_b": { "subject": "B", "body": "Body B" }
    });
    let metrics = json!({ "list_id": "11111111-1111-1111-1111-111111111111", "experiment": valid });
    let plan = plan_from_metrics(&metrics).ok().flatten();
    assert!(plan.is_some());

    let stale = json!({
        "enabled": true,
        "version": "v2",
        "reviewed_version": "v1",
        "weights": { "a": 45, "b": 45, "holdout": 10 },
        "variant_b": { "subject": "B", "body": "Body B" }
    });
    let error = plan_from_metrics(&json!({ "experiment": stale })).err();
    assert!(error.as_ref().is_some_and(|value| value.http_error().0 == StatusCode::CONFLICT));

    let bad_weights = json!({
        "enabled": true,
        "version": "v1",
        "reviewed_version": "v1",
        "weights": { "a": 50, "b": 50, "holdout": 0 },
        "variant_b": { "subject": "B", "body": "Body B" }
    });
    let error = plan_from_metrics(&json!({ "experiment": bad_weights })).err();
    assert!(error.as_ref().is_some_and(|value| value.http_error().0 == StatusCode::BAD_REQUEST));
}

#[test]
fn variant_b_uses_saved_copy_and_holdout_stays_out() {
    let contacts: Vec<RecipientRow> = ids(12)
        .into_iter()
        .map(|id| (id, format!("{id}@example.com"), None, None, Some(true), None))
        .collect();
    let plan = ExperimentPlan {
        version: "v1234abcd".to_string(),
        weights: weights(),
        roster_hash: Some(roster_hash(&ids(12))),
        variant_b_subject: Some("Subject B".to_string()),
        variant_b_body: Some("Body B".to_string()),
    };
    let assignment = bind(Some(&plan), &contacts).ok().flatten();
    let assignment = assignment.as_ref();
    assert!(assignment.is_some());
    let Some(assignment) = assignment else {
        return;
    };
    assert_eq!(assignment.counts.a, 6);
    assert_eq!(assignment.counts.b, 5);
    assert_eq!(assignment.counts.holdout, 1);
    let a_id = assignment
        .groups
        .iter()
        .find_map(|(id, group)| (*group == ExperimentGroup::VariantA).then_some(*id));
    let b_id = assignment
        .groups
        .iter()
        .find_map(|(id, group)| (*group == ExperimentGroup::VariantB).then_some(*id));
    let holdout_id = assignment
        .groups
        .iter()
        .find_map(|(id, group)| (*group == ExperimentGroup::Holdout).then_some(*id));
    assert!(a_id.is_some() && b_id.is_some() && holdout_id.is_some());
    if let (Some(a_id), Some(b_id)) = (a_id, b_id) {
        let (a_subject, a_body) = assignment.variant_content(a_id, "Subject A", "Body A");
        assert_eq!((a_subject, a_body), ("Subject A", "Body A"));
        let (b_subject, b_body) = assignment.variant_content(b_id, "Subject A", "Body A");
        assert_eq!((b_subject, b_body), ("Subject B", "Body B"));
    }
}

#[test]
fn roster_drift_blocks_publish() {
    let contacts: Vec<RecipientRow> = ids(3)
        .into_iter()
        .map(|id| (id, format!("{id}@example.com"), None, None, Some(true), None))
        .collect();
    let plan = ExperimentPlan {
        version: "v1234abcd".to_string(),
        weights: weights(),
        roster_hash: Some(roster_hash(&ids(4))),
        variant_b_subject: Some("Subject B".to_string()),
        variant_b_body: None,
    };
    let error = bind(Some(&plan), &contacts).err();
    assert!(error.is_some());
}
