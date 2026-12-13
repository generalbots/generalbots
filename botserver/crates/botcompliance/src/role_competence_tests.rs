//! Offline tests for role competence and handover coverage (#3591).

use super::test_support::*;
use super::*;

#[test]
fn role_registration_requires_a_capability_for_every_responsibility() {
    let mut service = service();
    let mut missing = role("operator", &[SecurityResponsibility::IncidentCoordination]);
    missing.capabilities.clear();
    let error = service
        .register_role(missing)
        .expect_err("a responsibility without a capability is rejected");
    assert!(error.to_string().contains("missing capability requirement"));

    let mut duplicate = role(
        "operator",
        &[
            SecurityResponsibility::IncidentCoordination,
            SecurityResponsibility::IncidentCoordination,
        ],
    );
    duplicate.capabilities.truncate(1);
    let error = service
        .register_role(duplicate)
        .expect_err("duplicate responsibilities are rejected");
    assert!(error.to_string().contains("duplicate responsibility"));
}

#[test]
fn capability_requirements_need_approved_and_unique_evidence() {
    let mut service = service();

    let mut no_evidence = role("operator", &[SecurityResponsibility::ReleaseApproval]);
    no_evidence.capabilities[0].required_evidence.clear();
    let error = service
        .register_role(no_evidence)
        .expect_err("a capability without evidence is rejected");
    assert!(error.to_string().contains("has no approved evidence"));

    let mut repeated = role("operator", &[SecurityResponsibility::ReleaseApproval]);
    repeated.capabilities[0].required_evidence = vec![
        EvidenceKind::PracticalExercise,
        EvidenceKind::PracticalExercise,
    ];
    let error = service
        .register_role(repeated)
        .expect_err("duplicate evidence is rejected");
    assert!(error.to_string().contains("duplicate evidence kind"));

    let mut negative_validity = role("operator", &[SecurityResponsibility::ReleaseApproval]);
    negative_validity.capabilities[0].validity_days = 0;
    let error = service
        .register_role(negative_validity)
        .expect_err("non-positive validity is rejected");
    assert!(error.to_string().contains("must be positive"));
}

#[test]
fn assessments_must_match_the_role_and_approved_evidence() {
    let mut service = service();
    service
        .register_role(role(
            "operator",
            &[SecurityResponsibility::PrivilegedAccessReview],
        ))
        .expect("a complete role is registered");

    let unknown = assessment(
        "missing-role",
        SecurityResponsibility::PrivilegedAccessReview,
        EvidenceKind::PracticalExercise,
        Utc::now(),
    );
    let error = service
        .record_assessment(unknown)
        .expect_err("unknown roles are rejected");
    assert!(error.to_string().contains("unknown role"));

    let unapproved = assessment(
        "operator",
        SecurityResponsibility::PrivilegedAccessReview,
        EvidenceKind::ExternalCertification,
        Utc::now(),
    );
    let error = service
        .record_assessment(unapproved)
        .expect_err("unapproved evidence is rejected");
    assert!(error.to_string().contains("is not approved evidence"));

    let out_of_scope = assessment(
        "operator",
        SecurityResponsibility::ServiceRecovery,
        EvidenceKind::PracticalExercise,
        Utc::now(),
    );
    let error = service
        .record_assessment(out_of_scope)
        .expect_err("responsibilities outside the role are rejected");
    assert!(error.to_string().contains("does not own"));
}

#[test]
fn competence_state_tracks_expiry_without_scores() {
    let now = Utc::now();
    let base = CompetenceAssessment {
        id: Uuid::new_v4(),
        subject_ref: "subject-7f3a".to_string(),
        role_id: "operator".to_string(),
        responsibility: SecurityResponsibility::IncidentCoordination,
        evidence_kind: EvidenceKind::PracticalExercise,
        assessed_at: now,
        expires_at: now + Duration::days(40),
        evidence_ref: "restricted://evidence/assessment/17".to_string(),
        assessor_role: "security-lead".to_string(),
        appointment: AppointmentKind::RoleChange,
    };
    assert_eq!(base.state_at(now), CompetenceState::Current);

    let mut expiring = base.clone();
    expiring.expires_at = now + Duration::days(10);
    assert_eq!(expiring.state_at(now), CompetenceState::ExpiringSoon);
    assert!(expiring.is_current(now));

    let mut expired = base;
    expired.expires_at = now - Duration::days(1);
    assert_eq!(expired.state_at(now), CompetenceState::Expired);
    assert!(!expired.is_current(now));
}

#[test]
fn coverage_requires_two_distinct_current_holders() {
    let mut service = service();
    service
        .register_role(role(
            "operator",
            &[SecurityResponsibility::IncidentCoordination],
        ))
        .expect("role is registered");

    let error = service
        .assign_coverage(CoverageAssignment {
            responsibility: SecurityResponsibility::IncidentCoordination,
            role_id: "operator".to_string(),
            primary_subject_ref: "same".to_string(),
            alternate_subject_ref: "same".to_string(),
        })
        .expect_err("the alternate must be a different subject");
    assert!(error.to_string().contains("different subject references"));

    assign(
        &mut service,
        SecurityResponsibility::IncidentCoordination,
        "operator",
        "subject-primary",
        "subject-alternate",
    );

    let mut primary = assessment(
        "operator",
        SecurityResponsibility::IncidentCoordination,
        EvidenceKind::PracticalExercise,
        Utc::now(),
    );
    primary.subject_ref = "subject-primary".to_string();
    service
        .record_assessment(primary)
        .expect("primary evidence is recorded");
    let mut primary_attestation = assessment(
        "operator",
        SecurityResponsibility::IncidentCoordination,
        EvidenceKind::ManagerAttestation,
        Utc::now(),
    );
    primary_attestation.subject_ref = "subject-primary".to_string();
    service
        .record_assessment(primary_attestation)
        .expect("primary attestation is recorded");

    let now = Utc::now();
    let report = service.coverage_report(now);
    let coverage = report
        .responsibilities
        .iter()
        .find(|coverage| coverage.responsibility == SecurityResponsibility::IncidentCoordination)
        .expect("the responsibility is always reported");
    assert!(coverage.primary_qualified);
    assert!(!coverage.alternate_qualified);
    assert_eq!(coverage.qualified_subjects, 1);
    assert!(!report.complete);

    let mut alternate = assessment(
        "operator",
        SecurityResponsibility::IncidentCoordination,
        EvidenceKind::PracticalExercise,
        Utc::now(),
    );
    alternate.subject_ref = "subject-alternate".to_string();
    service
        .record_assessment(alternate)
        .expect("alternate evidence is recorded");
    let mut alternate_attestation = assessment(
        "operator",
        SecurityResponsibility::IncidentCoordination,
        EvidenceKind::ManagerAttestation,
        Utc::now(),
    );
    alternate_attestation.subject_ref = "subject-alternate".to_string();
    service
        .record_assessment(alternate_attestation)
        .expect("alternate attestation is recorded");

    let report = service.coverage_report(now);
    let coverage = report
        .responsibilities
        .iter()
        .find(|coverage| coverage.responsibility == SecurityResponsibility::IncidentCoordination)
        .expect("the responsibility is always reported");
    assert!(coverage.alternate_qualified);
    assert_eq!(coverage.qualified_subjects, 2);
    assert_eq!(report.expired_evidence, 0);
}

#[test]
fn coverage_reports_missing_and_expired_holders() {
    let mut service = service();
    service
        .register_role(role(
            "operator",
            &[SecurityResponsibility::ServiceRecovery],
        ))
        .expect("role is registered");
    assign(
        &mut service,
        SecurityResponsibility::ServiceRecovery,
        "operator",
        "subject-primary",
        "subject-alternate",
    );

    let now = Utc::now();
    let report = service.coverage_report(now);
    let coverage = report
        .responsibilities
        .iter()
        .find(|coverage| coverage.responsibility == SecurityResponsibility::ServiceRecovery)
        .expect("the responsibility is always reported");
    assert!(!coverage.primary_qualified);
    assert!(!coverage.alternate_qualified);
    assert_eq!(coverage.qualified_subjects, 0);

    let mut primary = assessment(
        "operator",
        SecurityResponsibility::ServiceRecovery,
        EvidenceKind::PracticalExercise,
        now - Duration::days(400),
    );
    primary.subject_ref = "subject-primary".to_string();
    service
        .record_assessment(primary)
        .expect("historical evidence is recorded");
    let mut primary_attestation = assessment(
        "operator",
        SecurityResponsibility::ServiceRecovery,
        EvidenceKind::ManagerAttestation,
        now - Duration::days(400),
    );
    primary_attestation.subject_ref = "subject-primary".to_string();
    service
        .record_assessment(primary_attestation)
        .expect("historical attestation is recorded");

    let report = service.coverage_report(now);
    let coverage = report
        .responsibilities
        .iter()
        .find(|coverage| coverage.responsibility == SecurityResponsibility::ServiceRecovery)
        .expect("the responsibility is always reported");
    assert!(!coverage.primary_qualified);
    assert_eq!(coverage.expired_evidence, 2);
}
