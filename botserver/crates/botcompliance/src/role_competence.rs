//! Role-specific security competence and handover coverage (#3591).
//!
//! ISO 27001 readiness asks for evidence that privileged reviewers, release
//! approvers, incident coordinators and recovery operators are competent for
//! their responsibilities, and that a qualified alternate covers each critical
//! function. This module keeps that evidence as a restricted, subject-keyed
//! ledger and exposes only aggregate coverage.
//!
//! No customer data, names or individual scores are modelled here: records use
//! opaque `subject_ref` values supplied by the caller and the aggregate report
//! carries counts and gap state only.

use anyhow::{anyhow, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// A competence that expires within this window is flagged for review.
pub const EXPIRY_WARNING_DAYS: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SecurityResponsibility {
    PrivilegedAccessReview,
    ReleaseApproval,
    IncidentCoordination,
    ServiceRecovery,
}

impl SecurityResponsibility {
    pub const ALL: [Self; 4] = [
        Self::PrivilegedAccessReview,
        Self::ReleaseApproval,
        Self::IncidentCoordination,
        Self::ServiceRecovery,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PrivilegedAccessReview => "privileged access review",
            Self::ReleaseApproval => "release approval",
            Self::IncidentCoordination => "incident coordination",
            Self::ServiceRecovery => "service recovery",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppointmentKind {
    NewStarter,
    RoleChange,
    Contractor,
    Handover,
    Departure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum EvidenceKind {
    PracticalExercise,
    WrittenAssessment,
    SupervisedShift,
    ExternalCertification,
    ManagerAttestation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompetenceState {
    Current,
    ExpiringSoon,
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExerciseOutcome {
    Pass,
    PassWithCoaching,
    ReassessmentRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionReason {
    ExpiredCompetence,
    MissingCoverage,
    ExerciseReassessment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ActionStatus {
    Open,
    Reviewed,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TrackerStatus {
    Draft,
    InReview,
    Approved,
    Expired,
}

/// The owner, review cadence and restricted reference attached to the tracker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewMetadata {
    pub owner_role: String,
    pub review_period_days: i64,
    pub restricted_evidence_ref: String,
    pub status: TrackerStatus,
}

/// The approved evidence and validity for one critical responsibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityRequirement {
    pub responsibility: SecurityResponsibility,
    pub required_evidence: Vec<EvidenceKind>,
    pub validity_days: i64,
    pub review_period_days: i64,
}

/// A role's in-scope responsibilities and the evidence that proves competence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleProfile {
    pub role_id: String,
    pub title: String,
    pub responsibilities: Vec<SecurityResponsibility>,
    pub capabilities: Vec<CapabilityRequirement>,
}

impl RoleProfile {
    fn requirement(
        &self,
        responsibility: SecurityResponsibility,
    ) -> Option<&CapabilityRequirement> {
        self.capabilities
            .iter()
            .find(|capability| capability.responsibility == responsibility)
    }
}

/// A restricted competence record. `subject_ref` is an opaque reference, never
/// a person's name or employee number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompetenceAssessment {
    pub id: Uuid,
    pub subject_ref: String,
    pub role_id: String,
    pub responsibility: SecurityResponsibility,
    pub evidence_kind: EvidenceKind,
    pub assessed_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub evidence_ref: String,
    pub assessor_role: String,
    pub appointment: AppointmentKind,
}

impl CompetenceAssessment {
    pub fn state_at(&self, now: DateTime<Utc>) -> CompetenceState {
        if self.expires_at <= now {
            CompetenceState::Expired
        } else if self.expires_at <= now + Duration::days(EXPIRY_WARNING_DAYS) {
            CompetenceState::ExpiringSoon
        } else {
            CompetenceState::Current
        }
    }

    pub fn is_current(&self, now: DateTime<Utc>) -> bool {
        self.expires_at > now
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssessmentRequest {
    pub subject_ref: String,
    pub role_id: String,
    pub responsibility: SecurityResponsibility,
    pub evidence_kind: EvidenceKind,
    pub assessed_at: DateTime<Utc>,
    pub evidence_ref: String,
    pub assessor_role: String,
    pub appointment: AppointmentKind,
}

/// A private practical exercise. Gaps, coaching and reassessment stay in the
/// restricted record and are never copied into the aggregate report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PracticalExercise {
    pub id: Uuid,
    pub subject_ref: String,
    pub responsibility: SecurityResponsibility,
    pub procedure_ref: String,
    pub performed_at: DateTime<Utc>,
    pub outcome: ExerciseOutcome,
    pub gaps: Vec<String>,
    pub coaching: Option<String>,
    pub reassessment_due: Option<DateTime<Utc>>,
    pub private_record_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExerciseRequest {
    pub subject_ref: String,
    pub responsibility: SecurityResponsibility,
    pub procedure_ref: String,
    pub performed_at: DateTime<Utc>,
    pub outcome: ExerciseOutcome,
    pub gaps: Vec<String>,
    pub coaching: Option<String>,
    pub reassessment_due: Option<DateTime<Utc>>,
    pub private_record_ref: String,
}

/// Names the primary and alternate holder of a critical function. Both must be
/// competent under the same role requirement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageAssignment {
    pub responsibility: SecurityResponsibility,
    pub role_id: String,
    pub primary_subject_ref: String,
    pub alternate_subject_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoverRequest {
    pub role_id: String,
    pub responsibility: SecurityResponsibility,
    pub outgoing_subject_ref: String,
    pub incoming_subject_ref: String,
    pub effective_at: DateTime<Utc>,
    pub trigger: AppointmentKind,
    pub evidence_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoverCheck {
    pub responsibility: SecurityResponsibility,
    pub role_id: String,
    pub incoming_subject_ref: String,
    pub ready: bool,
    pub missing_evidence: Vec<EvidenceKind>,
    pub required_action: Option<ActionReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandoverRecord {
    pub id: Uuid,
    pub role_id: String,
    pub responsibility: SecurityResponsibility,
    pub outgoing_subject_ref: String,
    pub incoming_subject_ref: String,
    pub effective_at: DateTime<Utc>,
    pub trigger: AppointmentKind,
    pub evidence_ref: String,
    pub verified: bool,
}

/// A reviewed action raised by an expiry or a coverage gap. Only the aggregate
/// report is allowed to surface these as counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewedAction {
    pub id: Uuid,
    pub reason: ActionReason,
    pub responsibility: SecurityResponsibility,
    pub subject_ref: Option<String>,
    pub raised_at: DateTime<Utc>,
    pub due_at: DateTime<Utc>,
    pub status: ActionStatus,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub reviewed_by_role: Option<String>,
    pub restricted_evidence_ref: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponsibilityCoverage {
    pub responsibility: SecurityResponsibility,
    pub primary_qualified: bool,
    pub alternate_qualified: bool,
    pub qualified_subjects: usize,
    pub expired_evidence: usize,
    pub open_actions: usize,
}

/// Aggregate status for the tracker. It deliberately contains no subject,
/// evidence reference, score or performance detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverageReport {
    pub generated_at: DateTime<Utc>,
    pub review: ReviewMetadata,
    pub complete: bool,
    pub responsibilities: Vec<ResponsibilityCoverage>,
    pub expired_evidence: usize,
    pub open_actions: usize,
}

mod service;

pub use service::RoleCompetenceService;

#[cfg(test)]
#[path = "role_competence_test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "role_competence_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "role_competence_handover_tests.rs"]
mod handover_tests;
