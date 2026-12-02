use super::*;
use serde_json::json;

fn request(confirmed: bool, reason: Option<&str>) -> UpdateVerification {
    UpdateVerification {
        status: "approved".to_string(),
        documents: None,
        confirmed,
        reason: reason.map(str::to_string),
    }
}

#[test]
fn forged_body_reviewer_is_ignored_and_never_audited() {
    // An attacker attempts to attribute the approval to an arbitrary UUID.
    let forged = Uuid::new_v4().to_string();
    let body = json!({
        "status": "approved",
        "reviewed_by": forged,
        "documents": []
    });
    let req: UpdateVerification =
        serde_json::from_value(body).expect("unknown fields are ignored by serde");
    // Reviewer is no longer part of the wire contract, so the forged value
    // cannot be echoed back to the caller either.
    let echoed = serde_json::to_string(&req).expect("serialize request");
    assert!(
        !echoed.contains(&forged),
        "forged reviewer echoed: {echoed}"
    );

    // The audit actor is derived from the verified claim, not the body.
    let verified_subject = "verified-user-123";
    let actor = audit_actor_from_claim(Some(verified_subject.to_string()));
    assert_eq!(
        actor, verified_subject,
        "actor must be the authenticated user"
    );
    assert_ne!(
        actor, forged,
        "forged body actor must never be the audit actor"
    );

    let branch = Uuid::new_v4();
    let case_id = Uuid::new_v4();
    let at = Utc::now();
    let event = build_state_change_audit(&actor, branch, case_id, "pending", "approved", at);
    assert_eq!(event.actor_id, verified_subject);
    assert_ne!(event.actor_id, forged);
    assert_eq!(
        event.at, at,
        "audit timestamp must come from the server clock"
    );

    // No (or a blank) verified claim degrades to `system`, never to a value
    // supplied by the caller.
    assert_eq!(audit_actor_from_claim(None), "system");
    assert_eq!(audit_actor_from_claim(Some("  ".to_string())), "system");
}

#[test]
fn an_approved_case_without_confirmation_is_refused() {
    let error = validate_decision(Uuid::nil(), KycState::Approved, &request(false, None))
        .expect_err("a terminal decision must not be implicit");
    assert_eq!(error.0, StatusCode::PRECONDITION_REQUIRED);
    assert!(error.1.contains("confirmed"), "{}", error.1);
}

#[test]
fn a_confirmed_approval_passes() {
    let reason = validate_decision(
        Uuid::nil(),
        KycState::Approved,
        &request(true, Some("  documents checked  ")),
    )
    .expect("confirmed approval");
    assert_eq!(reason.as_deref(), Some("documents checked"));
}

#[test]
fn a_rejection_needs_confirmation_and_a_reason() {
    let unconfirmed = validate_decision(
        Uuid::nil(),
        KycState::Rejected,
        &request(false, Some("fraud")),
    )
    .expect_err("unconfirmed rejection");
    assert_eq!(unconfirmed.0, StatusCode::PRECONDITION_REQUIRED);

    let no_reason = validate_decision(Uuid::nil(), KycState::Rejected, &request(true, Some("  ")))
        .expect_err("a rejection without a reason");
    assert_eq!(no_reason.0, StatusCode::BAD_REQUEST);

    let ok = validate_decision(
        Uuid::nil(),
        KycState::Rejected,
        &request(true, Some("fraud")),
    )
    .expect("confirmed rejection with reason");
    assert_eq!(ok.as_deref(), Some("fraud"));
}

#[test]
fn a_non_terminal_transition_needs_no_confirmation() {
    assert!(validate_decision(Uuid::nil(), KycState::UnderReview, &request(false, None)).is_ok());
    assert!(validate_decision(
        Uuid::nil(),
        KycState::LivenessRequired,
        &request(false, None)
    )
    .is_ok());
}

#[test]
fn the_timeline_line_carries_the_risk_and_the_reason() {
    let approved = crate::timeline::description(KycState::Approved, Some(62), None, "u2");
    assert!(approved.contains("62"));
    assert!(approved.contains("u2"));
    let rejected =
        crate::timeline::description(KycState::Rejected, Some(88), Some("forged id"), "u2");
    assert!(rejected.contains("forged id"));
    let no_score = crate::timeline::description(KycState::Approved, None, None, "u2");
    assert!(no_score.contains("n/a"));
}
