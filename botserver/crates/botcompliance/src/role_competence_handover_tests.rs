//! Offline tests for role competence and handover coverage (#3591).

use super::test_support::*;
use super::*;

#[test]
fn handover_is_blocked_until_the_incoming_holder_is_competent() {
    let mut service = service();
    service
        .register_role(role(
            "operator",
            &[SecurityResponsibility::IncidentCoordination],
        ))
        .expect("role is registered");

    let mut outgoing = assessment(
        "operator",
        SecurityResponsibility::IncidentCoordination,
        EvidenceKind::PracticalExercise,
        Utc::now(),
    );
    outgoing.subject_ref = "subject-outgoing".to_string();
    service
        .record_assessment(outgoing)
        .expect("outgoing evidence is recorded");

    let mut incoming = assessment(
        "operator",
        SecurityResponsibility::IncidentCoordination,
        EvidenceKind::PracticalExercise,
        Utc::now(),
    );
    incoming.subject_ref = "subject-incoming".to_string();
    service
        .record_assessment(incoming)
        .expect("incoming evidence is recorded");

    let request = HandoverRequest {
        role_id: "operator".to_string(),
        responsibility: SecurityResponsibility::IncidentCoordination,
        outgoing_subject_ref: "subject-outgoing".to_string(),
        incoming_subject_ref: "subject-incoming".to_string(),
        effective_at: Utc::now(),
        trigger: AppointmentKind::Handover,
        evidence_ref: "restricted://evidence/handover/9".to_string(),
    };

    let check = service
        .check_handover(&request)
        .expect("handover can be assessed");
    assert!(!check.ready);
    assert_eq!(
        check.missing_evidence,
        vec![EvidenceKind::ManagerAttestation]
    );
    assert_eq!(check.required_action, Some(ActionReason::MissingCoverage));

    let error = service
        .record_handover(request.clone())
        .expect_err("incomplete handover is blocked");
    assert!(error.to_string().contains("missing evidence"));

    let mut attestation = assessment(
        "operator",
        SecurityResponsibility::IncidentCoordination,
        EvidenceKind::ManagerAttestation,
        Utc::now(),
    );
    attestation.subject_ref = "subject-incoming".to_string();
    service
        .record_assessment(attestation)
        .expect("incoming attestation is recorded");

    let check = service
        .check_handover(&request)
        .expect("handover can be re-assessed");
    assert!(check.ready);
    assert!(check.missing_evidence.is_empty());

    let record = service
        .record_handover(request)
        .expect("complete handover is recorded");
    assert!(record.verified);
    assert_eq!(record.incoming_subject_ref, "subject-incoming");
}

#[test]
fn a_handover_needs_two_different_subject_references() {
    let mut service = service();
    service
        .register_role(role(
            "operator",
            &[SecurityResponsibility::ReleaseApproval],
        ))
        .expect("role is registered");

    let request = HandoverRequest {
        role_id: "operator".to_string(),
        responsibility: SecurityResponsibility::ReleaseApproval,
        outgoing_subject_ref: "subject-one".to_string(),
        incoming_subject_ref: "subject-one".to_string(),
        effective_at: Utc::now(),
        trigger: AppointmentKind::Handover,
        evidence_ref: "restricted://evidence/handover/10".to_string(),
    };
    let error = service
        .check_handover(&request)
        .expect_err("the same person cannot hand over to themselves");
    assert!(error.to_string().contains("two different subject references"));
}

#[test]
fn expired_evidence_raises_one_reviewed_action() {
    let mut service = service();
    service
        .register_role(role(
            "operator",
            &[SecurityResponsibility::PrivilegedAccessReview],
        ))
        .expect("role is registered");

    let now = Utc::now();
    record(
        &mut service,
        "operator",
        SecurityResponsibility::PrivilegedAccessReview,
        EvidenceKind::PracticalExercise,
        now - Duration::days(400),
    );

    assert_eq!(service.review_expiries(now), 1);
    assert_eq!(service.review_expiries(now), 0, "actions are idempotent");

    let report = service.coverage_report(now);
    assert_eq!(report.expired_evidence, 1);
    assert_eq!(report.open_actions, 1);

    let action_id = service.actions[0].id;
    let reviewed = service
        .review_action(
            action_id,
            "security-lead",
            ActionStatus::Reviewed,
        )
        .expect("an open action can be reviewed");
    assert_eq!(reviewed.status, ActionStatus::Reviewed);
    assert_eq!(reviewed.reviewed_by_role.as_deref(), Some("security-lead"));
    assert!(reviewed.reviewed_at.is_some());

    let report = service.coverage_report(now);
    assert_eq!(report.open_actions, 0);

    let error = service
        .review_action(action_id, "security-lead", ActionStatus::Closed)
        .expect_err("an action cannot be reviewed twice");
    assert!(error.to_string().contains("already been reviewed"));
}

#[test]
fn practical_exercises_record_private_gaps_and_coaching() {
    let mut service = service();

    let passing_with_gaps = ExerciseRequest {
        subject_ref: "subject-7f3a".to_string(),
        responsibility: SecurityResponsibility::IncidentCoordination,
        procedure_ref: "restricted://procedures/incident-response".to_string(),
        performed_at: Utc::now(),
        outcome: ExerciseOutcome::Pass,
        gaps: vec!["late escalation".to_string()],
        coaching: None,
        reassessment_due: None,
        private_record_ref: "restricted://private/exercise/3".to_string(),
    };
    let error = service
        .record_exercise(passing_with_gaps)
        .expect_err("a pass cannot hide gaps");
    assert!(error.to_string().contains("cannot record gaps"));

    let reassessment_without_due = ExerciseRequest {
        subject_ref: "subject-7f3a".to_string(),
        responsibility: SecurityResponsibility::IncidentCoordination,
        procedure_ref: "restricted://procedures/incident-response".to_string(),
        performed_at: Utc::now(),
        outcome: ExerciseOutcome::ReassessmentRequired,
        gaps: vec!["late escalation".to_string()],
        coaching: Some("coached on escalation timing".to_string()),
        reassessment_due: None,
        private_record_ref: "restricted://private/exercise/3".to_string(),
    };
    let error = service
        .record_exercise(reassessment_without_due)
        .expect_err("reassessment needs a due date");
    assert!(error.to_string().contains("requires a due date"));

    let request = ExerciseRequest {
        subject_ref: "subject-7f3a".to_string(),
        responsibility: SecurityResponsibility::IncidentCoordination,
        procedure_ref: "restricted://procedures/incident-response".to_string(),
        performed_at: Utc::now(),
        outcome: ExerciseOutcome::ReassessmentRequired,
        gaps: vec!["late escalation".to_string()],
        coaching: Some("coached on escalation timing".to_string()),
        reassessment_due: Some(Utc::now() + Duration::days(14)),
        private_record_ref: "restricted://private/exercise/3".to_string(),
    };
    let exercise = service
        .record_exercise(request)
        .expect("a private exercise is recorded");
    assert_eq!(exercise.gaps, vec!["late escalation".to_string()]);
    assert_eq!(
        exercise.coaching.as_deref(),
        Some("coached on escalation timing")
    );
    assert!(exercise.reassessment_due.is_some());

    let report = service.coverage_report(Utc::now());
    assert_eq!(report.open_actions, 1);
    let json = serde_json::to_string(&report).expect("the aggregate report serialises");
    assert!(!json.contains("subject-7f3a"));
    assert!(!json.contains("restricted://private/exercise/3"));
    assert!(!json.contains("late escalation"));
    assert!(!json.contains("coached"));
}

#[test]
fn a_clean_tracker_is_complete_only_when_all_functions_have_alternates() {
    let mut service = service();
    service
        .register_role(role("operator", &SecurityResponsibility::ALL))
        .expect("the role owns every critical function");
    assign_all(&mut service, "operator");

    let now = Utc::now();
    let before = service.coverage_report(now);
    assert!(!before.complete);

    for responsibility in SecurityResponsibility::ALL {
        for evidence_kind in REQUIRED {
            for subject in ["subject-primary", "subject-alternate"] {
                let mut request = assessment("operator", responsibility, evidence_kind, now);
                request.subject_ref = subject.to_string();
                service
                    .record_assessment(request)
                    .expect("current evidence is recorded");
            }
        }
    }

    let report = service.coverage_report(now);
    assert!(report.complete);
    assert_eq!(report.expired_evidence, 0);
    assert_eq!(report.open_actions, 0);
    assert_eq!(report.review.owner_role, "security-lead");
    assert_eq!(report.review.review_period_days, 90);
    assert_eq!(
        report.review.restricted_evidence_ref,
        "restricted://tracker/role-competence"
    );
    assert_eq!(report.review.status, TrackerStatus::Approved);
    for coverage in &report.responsibilities {
        assert!(coverage.primary_qualified);
        assert!(coverage.alternate_qualified);
        assert_eq!(coverage.qualified_subjects, 2);
    }
}
