//! Shared fixtures for the role competence tests (#3591).

use super::*;

pub(super) const REQUIRED: [EvidenceKind; 2] = [
    EvidenceKind::PracticalExercise,
    EvidenceKind::ManagerAttestation,
];

pub(super) fn metadata() -> ReviewMetadata {
    ReviewMetadata {
        owner_role: "security-lead".to_string(),
        review_period_days: 90,
        restricted_evidence_ref: "restricted://tracker/role-competence".to_string(),
        status: TrackerStatus::Approved,
    }
}

pub(super) fn service() -> RoleCompetenceService {
    RoleCompetenceService::new(metadata())
}

pub(super) fn capability(responsibility: SecurityResponsibility) -> CapabilityRequirement {
    CapabilityRequirement {
        responsibility,
        required_evidence: REQUIRED.to_vec(),
        validity_days: 365,
        review_period_days: 90,
    }
}

pub(super) fn role(role_id: &str, responsibilities: &[SecurityResponsibility]) -> RoleProfile {
    RoleProfile {
        role_id: role_id.to_string(),
        title: "Privileged security operator".to_string(),
        responsibilities: responsibilities.to_vec(),
        capabilities: responsibilities.iter().copied().map(capability).collect(),
    }
}

pub(super) fn assessment(
    role_id: &str,
    responsibility: SecurityResponsibility,
    evidence_kind: EvidenceKind,
    assessed_at: DateTime<Utc>,
) -> AssessmentRequest {
    AssessmentRequest {
        subject_ref: "subject-7f3a".to_string(),
        role_id: role_id.to_string(),
        responsibility,
        evidence_kind,
        assessed_at,
        evidence_ref: "restricted://evidence/assessment/17".to_string(),
        assessor_role: "security-lead".to_string(),
        appointment: AppointmentKind::NewStarter,
    }
}

pub(super) fn record(
    service: &mut RoleCompetenceService,
    role_id: &str,
    responsibility: SecurityResponsibility,
    evidence_kind: EvidenceKind,
    assessed_at: DateTime<Utc>,
) -> CompetenceAssessment {
    service
        .record_assessment(assessment(
            role_id,
            responsibility,
            evidence_kind,
            assessed_at,
        ))
        .expect("a valid assessment is recorded")
}

pub(super) fn assign(
    service: &mut RoleCompetenceService,
    responsibility: SecurityResponsibility,
    role_id: &str,
    primary: &str,
    alternate: &str,
) {
    service
        .assign_coverage(CoverageAssignment {
            responsibility,
            role_id: role_id.to_string(),
            primary_subject_ref: primary.to_string(),
            alternate_subject_ref: alternate.to_string(),
        })
        .expect("a valid coverage assignment is stored");
}

pub(super) fn assign_all(service: &mut RoleCompetenceService, role_id: &str) {
    for responsibility in SecurityResponsibility::ALL {
        assign(
            service,
            responsibility,
            role_id,
            "subject-primary",
            "subject-alternate",
        );
    }
}
