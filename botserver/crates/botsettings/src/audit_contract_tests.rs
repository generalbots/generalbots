use super::*;
use serde_json::json;

fn attempt<'a>(outcome: Outcome, correlation_id: Uuid, note: Option<&'a str>) -> ChangeEvent<'a> {
    ChangeEvent {
        action: "role.update",
        actor_class: ActorClass::Admin,
        actor_id: Uuid::nil(),
        authorized_scope: Some("rbac"),
        target_type: "role",
        target_id: Some(Uuid::nil()),
        decision: Decision::Allow,
        outcome,
        policy_revision: Some(4),
        revision: Some(42),
        diff: None,
        correlation_id: Some(correlation_id),
        note,
    }
}

fn event<'a>(
    outcome: Outcome,
    diff: Option<DiffSummary>,
    note: Option<&'a str>,
) -> ChangeEvent<'a> {
    let mut change = attempt(outcome, Uuid::nil(), note);
    change.diff = diff;
    change
}

fn parse(details: &str) -> serde_json::Value {
    match serde_json::from_str(details) {
        Ok(value) => value,
        Err(error) => panic!("audit envelope must be valid JSON: {error}"),
    }
}

#[test]
fn the_envelope_records_actor_action_target_decision_revision_and_diff() {
    let details = event(
        Outcome::Completed,
        Some(DiffSummary::new().changed(["display_name", "description"])),
        Some("updated role"),
    )
    .to_details();
    let envelope = parse(&details);

    assert_eq!(envelope["v"], json!(AUDIT_EVENT_VERSION));
    assert_eq!(envelope["action"], json!("role.update"));
    assert_eq!(envelope["actor_class"], json!("admin"));
    assert_eq!(envelope["authorized_scope"], json!("rbac"));
    assert_eq!(envelope["object"]["type"], json!("role"));
    assert_eq!(envelope["decision"], json!("allow"));
    assert_eq!(envelope["outcome"], json!("completed"));
    assert_eq!(envelope["policy_revision"], json!(4));
    assert_eq!(envelope["revision"], json!(42));
    assert_eq!(
        envelope["diff"]["changed"],
        json!(["display_name", "description"])
    );
    assert!(envelope.get("correlation_id").is_some());
}

#[test]
fn an_attempted_change_is_distinguishable_from_a_completed_one() {
    let attempted = parse(&event(Outcome::Attempted, None, None).to_details());
    let completed = parse(&event(Outcome::Completed, None, None).to_details());
    let refused = parse(&event(Outcome::Refused, None, None).to_details());

    assert_eq!(attempted["outcome"], json!("attempted"));
    assert_eq!(completed["outcome"], json!("completed"));
    assert_eq!(refused["outcome"], json!("refused"));
    assert_ne!(attempted["outcome"], completed["outcome"]);
    assert!(!Outcome::Attempted.succeeded());
    assert!(Outcome::Completed.succeeded());
}

#[test]
fn a_note_cannot_smuggle_a_secret_into_the_trail() {
    let details = event(
        Outcome::Completed,
        None,
        Some(
            "rotate token=ghp_supersecret password: hunter2 \
             https://hooks.example.com/services/T000/B000/SUPERSECRET",
        ),
    )
    .to_details();

    for secret in ["ghp_supersecret", "hunter2", "SUPERSECRET", "/services/"] {
        assert!(!details.contains(secret), "{secret} survived in {details}");
    }
    assert!(details.contains("token=[redacted]"), "{details}");
}

#[test]
fn the_diff_records_field_names_and_never_the_field_value() {
    let details = event(
        Outcome::Completed,
        Some(DiffSummary::new().changed(["status"]).added(["owner_id"])),
        None,
    )
    .to_details();
    let envelope = parse(&details);

    assert_eq!(envelope["diff"]["changed"], json!(["status"]));
    assert_eq!(envelope["diff"]["added"], json!(["owner_id"]));
    // A value is not a parameter of the diff API, so it cannot be stored.
    assert!(!details.contains("active"));
    assert!(!details.contains("user@example.test"));
}

#[test]
fn a_credential_shaped_field_name_is_redacted_before_it_is_stored() {
    let details = event(
        Outcome::Completed,
        Some(DiffSummary::new().changed(["api_key=\"sk-live-999\""])),
        None,
    )
    .to_details();

    assert!(!details.contains("sk-live-999"), "{details}");
    assert!(details.contains("[redacted]"), "{details}");
}

#[test]
fn the_diff_is_bounded_and_empty_summaries_are_omitted() {
    let fields: Vec<String> = (0..100).map(|index| format!("field_{index}")).collect();
    let summary = DiffSummary::new().changed(fields);
    assert_eq!(summary.field_count(), MAX_DIFF_FIELDS);
    assert!(!summary.is_empty());

    let envelope = parse(&event(Outcome::Completed, Some(summary), None).to_details());
    assert_eq!(
        envelope["diff"]["changed"]
            .as_array()
            .map(|values| values.len()),
        Some(MAX_DIFF_FIELDS)
    );

    let empty = parse(&event(Outcome::Completed, None, None).to_details());
    assert!(empty["diff"].is_null());
}

#[test]
fn a_legacy_prose_note_has_no_contract_version() {
    assert_eq!(event_version("Created role 'analyst'"), None);
    assert_eq!(
        event_version("{\"v\":1,\"action\":\"role.create\"}"),
        Some(1)
    );
    assert_eq!(event_version("not json"), None);
}

#[test]
fn a_missing_principal_is_recorded_as_anonymous() {
    let (class, id) = actor_identity(None);
    assert_eq!(class, ActorClass::Anonymous);
    assert_eq!(id, Uuid::nil());
}

#[test]
fn the_actor_class_follows_the_authenticated_role() {
    let admin = botsecurity::auth::AuthenticatedUser::new(Uuid::nil(), "admin".to_string())
        .with_role(botsecurity::auth::Role::Admin);
    assert_eq!(ActorClass::from_user(&admin), ActorClass::Admin);

    let service = botsecurity::auth::AuthenticatedUser::service("digest");
    assert_eq!(ActorClass::from_user(&service), ActorClass::Service);

    let user = botsecurity::auth::AuthenticatedUser::new(Uuid::new_v4(), "user".to_string());
    assert_eq!(ActorClass::from_user(&user), ActorClass::User);

    let anonymous = botsecurity::auth::AuthenticatedUser::anonymous();
    assert_eq!(ActorClass::from_user(&anonymous), ActorClass::Anonymous);
}

#[test]
fn a_rollback_is_traceable_and_never_counts_as_success() {
    let correlation = Uuid::new_v4();
    let completed = parse(&attempt(Outcome::Completed, correlation, None).to_details());
    let rolled_back = parse(
        &attempt(
            Outcome::RolledBack,
            correlation,
            Some("reverted role grant"),
        )
        .to_details(),
    );

    assert_eq!(rolled_back["outcome"], json!("rolled_back"));
    assert_eq!(rolled_back["decision"], json!("allow"));
    assert_eq!(rolled_back["revision"], json!(42));
    assert_eq!(rolled_back["correlation_id"], completed["correlation_id"]);
    // A reversal is evidence of a change that happened, but never a success.
    assert!(!Outcome::RolledBack.succeeded());
    assert_eq!(Outcome::RolledBack.risk_level(), "warning");
    assert_eq!(Outcome::Failed.risk_level(), "high");
    assert_eq!(Outcome::Refused.risk_level(), "high");
}

#[test]
fn a_retry_shares_the_correlation_id_and_each_attempt_stays_distinct() {
    let correlation = Uuid::new_v4();
    let other = Uuid::new_v4();
    let attempted = parse(
        &attempt(
            Outcome::Attempted,
            correlation,
            Some("attempt 1 token=ghp_retry_secret"),
        )
        .to_details(),
    );
    let refused = parse(&attempt(Outcome::Refused, correlation, None).to_details());
    let completed =
        parse(&attempt(Outcome::Completed, correlation, Some("retry 2 succeeded")).to_details());
    let unrelated = parse(&attempt(Outcome::Completed, other, None).to_details());

    for envelope in [&attempted, &refused, &completed] {
        assert_eq!(
            envelope["correlation_id"],
            serde_json::Value::String(correlation.to_string())
        );
    }
    assert_eq!(attempted["outcome"], json!("attempted"));
    assert_eq!(refused["outcome"], json!("refused"));
    assert_eq!(completed["outcome"], json!("completed"));
    // The retry chain carries no payload, even when a note tried to hold one.
    assert!(!attempted.to_string().contains("ghp_retry_secret"));
    assert!(attempted.to_string().contains("[redacted]"));
    // A different operation stays a different trace.
    assert_ne!(
        unrelated["correlation_id"],
        serde_json::Value::String(correlation.to_string())
    );
}

#[test]
fn a_mandatory_recording_failure_fails_closed() {
    let change = event(Outcome::Completed, None, None);
    let recorded = record_change_through(&change, |row| {
        assert_eq!(row.event_type, "privileged_change");
        assert_eq!(row.actor_type, "admin");
        assert!(row.success);
        Err("audit store offline".to_string())
    });

    assert_eq!(recorded, Err(AuditUnavailable));
    assert_eq!(AuditUnavailable.to_string(), "audit storage is unavailable");

    // The handler contract: a high-impact mutation is only reached when the
    // trail was written, so a recording failure refuses the change.
    let mut mutation_applied = false;
    if recorded.is_ok() {
        mutation_applied = true;
    }
    assert!(
        !mutation_applied,
        "a privileged change must not apply without a trail"
    );
}

#[test]
fn a_best_effort_recording_failure_does_not_block_the_change() {
    let recorded =
        record_change_best_effort_through(event(Outcome::Attempted, None, None), |row| {
            assert_eq!(row.event_type, "privileged_change");
            assert!(!row.success);
            Err("audit store offline".to_string())
        });

    // `false` reports the incomplete trail; returning normally is the contract
    // for a non-critical change, which still applies.
    assert!(!recorded);
}

#[test]
fn a_persisted_best_effort_change_is_reported_as_recorded() {
    let recorded =
        record_change_best_effort_through(event(Outcome::Completed, None, None), |row| {
            assert!(row.success);
            assert_eq!(row.risk_level, "info");
            Ok(())
        });

    assert!(recorded);
}
