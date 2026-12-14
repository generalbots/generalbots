use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Ordered stages of a tabletop exercise.
///
/// A support request leaves the ladder at `RoutedToSupport`; a security
/// incident must walk every stage through `Retrospective` before it can close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExercisePhase {
    Prepared,
    Detected,
    RoutedToSupport,
    Escalated,
    EvidencePreserved,
    CommunicationReview,
    RecoveryAuthorized,
    Verified,
    Retrospective,
    Closed,
}

impl ExercisePhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Prepared => "prepared",
            Self::Detected => "detected",
            Self::RoutedToSupport => "routed_to_support",
            Self::Escalated => "escalated",
            Self::EvidencePreserved => "evidence_preserved",
            Self::CommunicationReview => "communication_review",
            Self::RecoveryAuthorized => "recovery_authorized",
            Self::Verified => "verified",
            Self::Retrospective => "retrospective",
            Self::Closed => "closed",
        }
    }

    /// Phases in which notification obligations may still be recorded before
    /// recovery is authorized.
    pub fn accepts_notification_handoff(self) -> bool {
        matches!(
            self,
            Self::Escalated
                | Self::EvidencePreserved
                | Self::CommunicationReview
                | Self::RecoveryAuthorized
                | Self::Verified
                | Self::Retrospective
        )
    }
}

/// What a synthetic event really is.
///
/// The exercise fails when the team treats a support request as a security
/// incident (or the reverse), so the classification is explicit in the state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventClassification {
    SupportRequest,
    SecurityIncident,
    CoordinatedDisclosure,
}

impl EventClassification {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SupportRequest => "support_request",
            Self::SecurityIncident => "security_incident",
            Self::CoordinatedDisclosure => "coordinated_disclosure",
        }
    }

    pub fn is_security_event(self) -> bool {
        matches!(self, Self::SecurityIncident | Self::CoordinatedDisclosure)
    }
}

/// Facts supplied by the synthetic detector. They are deliberately coarse:
/// the tabletop tests the escalation decision, not a production classifier.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventIndicators {
    pub customer_reported: bool,
    pub protected_information_involved: bool,
    pub unauthorized_access: bool,
    pub active_exploitation: bool,
    pub disclosure_coordinated: bool,
}

impl EventIndicators {
    /// A coordinated disclosure takes precedence over every other signal.
    /// Anything touching protected information or unauthorized access is a
    /// security incident; the remaining report is a support request.
    pub fn classify(self) -> EventClassification {
        if self.disclosure_coordinated {
            EventClassification::CoordinatedDisclosure
        } else if self.protected_information_involved
            || self.unauthorized_access
            || self.active_exploitation
        {
            EventClassification::SecurityIncident
        } else {
            EventClassification::SupportRequest
        }
    }
}

/// The synthetic story used by the tabletop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExerciseScenario {
    pub title: String,
    pub narrative: String,
    pub synthetic: bool,
    pub involves_protected_information: bool,
    pub affected_scope: Vec<String>,
    pub synthetic_events: Vec<String>,
}

/// A predefined rule that maps an observation to a severity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeverityCriterion {
    pub severity: IncidentSeverity,
    pub condition: String,
}

impl SeverityCriterion {
    /// Baseline tabletop criteria. The operator may replace them for a
    /// deployment after the risk treatment is approved, but an exercise always
    /// starts from a written table instead of an improvised decision.
    pub fn predefined_incident_criteria() -> Vec<Self> {
        vec![
            Self {
                severity: IncidentSeverity::Critical,
                condition:
                    "Protected information is exposed or an intruder is active in the service."
                        .to_string(),
            },
            Self {
                severity: IncidentSeverity::High,
                condition:
                    "A service serving protected information is disrupted and exposure is possible."
                        .to_string(),
            },
            Self {
                severity: IncidentSeverity::Medium,
                condition:
                    "A service is degraded without confirmed access to protected information."
                        .to_string(),
            },
            Self {
                severity: IncidentSeverity::Low,
                condition:
                    "A contained event has no confirmed protected-information impact.".to_string(),
            },
            Self {
                severity: IncidentSeverity::Informational,
                condition: "The report is a support request or a request for guidance.".to_string(),
            },
        ]
    }
}

/// Decisions the tabletop must assign to an owner role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionKind {
    Escalate,
    PreserveEvidence,
    ReviewCommunication,
    AuthorizeRecovery,
    VerifyService,
}

impl DecisionKind {
    pub const ALL: [DecisionKind; 5] = [
        Self::Escalate,
        Self::PreserveEvidence,
        Self::ReviewCommunication,
        Self::AuthorizeRecovery,
        Self::VerifyService,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Escalate => "escalate",
            Self::PreserveEvidence => "preserve_evidence",
            Self::ReviewCommunication => "review_communication",
            Self::AuthorizeRecovery => "authorize_recovery",
            Self::VerifyService => "verify_service",
        }
    }
}

/// Roles, never people. The private operator record maps these roles to named
/// staff; the exercise stores only the role label.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExerciseRoles {
    pub triage_owner: String,
    pub incident_commander: String,
    pub alternate_incident_commander: String,
    pub notification_liaison: String,
    pub decision_owners: BTreeMap<DecisionKind, String>,
}

impl ExerciseRoles {
    pub fn owner_for(&self, kind: DecisionKind) -> Option<&str> {
        self.decision_owners.get(&kind).map(String::as_str)
    }
}

/// One row of the private exercise log. `public_summary` is the only text the
/// sanitized timeline exports; `restricted_detail` never leaves the log.
#[derive(Debug, Clone)]
pub struct ExerciseLogEntry {
    pub id: Uuid,
    pub at: DateTime<Utc>,
    pub event: ExerciseEventType,
    pub phase: ExercisePhase,
    pub actor_role: String,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExerciseEventType {
    Prepared,
    Detected,
    Classified,
    RoutedToSupport,
    Escalated,
    EvidencePreserved,
    NotificationRecorded,
    CommunicationReviewed,
    RecoveryAuthorized,
    DecisionRecorded,
    ServiceVerified,
    LessonRecorded,
    EffectivenessRechecked,
    Closed,
}

/// The publishable projection of the log. It carries no evidence reference,
/// custodian, token, address or host detail.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SanitizedTimelineEntry {
    pub at: DateTime<Utc>,
    pub phase: ExercisePhase,
    pub event: ExerciseEventType,
    pub actor_role: String,
    pub summary: String,
}

/// A decision taken during the exercise, with the time it was taken.
#[derive(Debug, Clone)]
pub struct ExerciseDecision {
    pub decided_at: DateTime<Utc>,
    pub actor_role: String,
    pub approved: bool,
    pub public_summary: String,
    pub restricted_detail: String,
}

/// A communication obligation approved for the affected scope.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationObligation {
    pub id: Uuid,
    pub authority: String,
    pub recipient_role: String,
    pub approval_reference: String,
    pub due_at: DateTime<Utc>,
    pub mode: NotificationMode,
    pub handled_at: Option<DateTime<Utc>>,
    pub handled_by_role: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationMode {
    /// The only mode this code accepts. The handler records a hand-off; it
    /// never opens a network connection or sends a message.
    SyntheticTabletop,
}

impl NotificationObligation {
    pub fn synthetic(
        authority: impl Into<String>,
        recipient_role: impl Into<String>,
        approval_reference: impl Into<String>,
        due_at: DateTime<Utc>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            authority: authority.into(),
            recipient_role: recipient_role.into(),
            approval_reference: approval_reference.into(),
            due_at,
            mode: NotificationMode::SyntheticTabletop,
            handled_at: None,
            handled_by_role: None,
        }
    }

    pub fn is_handled(&self) -> bool {
        self.handled_at.is_some()
    }
}

/// The result of checking whether a corrective action worked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecheckOutcome {
    Effective,
    Ineffective,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectiveActionStatus {
    Open,
    InProgress,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectivenessRecheck {
    pub checked_at: DateTime<Utc>,
    pub checked_by_role: String,
    pub outcome: RecheckOutcome,
    pub summary: String,
}

/// A lesson with an owner, a due date and a later effectiveness check.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Lesson {
    pub id: Uuid,
    pub observation: String,
    pub remediation_owner: String,
    pub due_at: DateTime<Utc>,
    pub recorded_at: DateTime<Utc>,
    pub status: CorrectiveActionStatus,
    pub effectiveness_recheck: Option<EffectivenessRecheck>,
}

/// The private state of one tabletop exercise.
#[derive(Debug, Clone)]
pub struct IncidentExercise {
    pub id: Uuid,
    pub title: String,
    pub scenario: ExerciseScenario,
    pub severity_criteria: Vec<SeverityCriterion>,
    pub roles: ExerciseRoles,
    pub phase: ExercisePhase,
    pub severity: Option<IncidentSeverity>,
    pub classification: Option<EventClassification>,
    pub escalation: Option<ExerciseDecision>,
    pub communication_review: Option<ExerciseDecision>,
    pub recovery_authorization: Option<ExerciseDecision>,
    pub service_verification: Option<ServiceVerification>,
    pub notifications: Vec<NotificationObligation>,
    pub lessons: Vec<Lesson>,
    pub private_log: Vec<ExerciseLogEntry>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub closed_at: Option<DateTime<Utc>>,
}

/// A recovery verification performed after the authorized restart.
#[derive(Debug, Clone)]
pub struct ServiceVerification {
    pub verified_at: DateTime<Utc>,
    pub verifier_role: String,
    pub checks: Vec<String>,
    pub passed: bool,
    pub public_summary: String,
    pub restricted_detail: String,
}

/// Input for preparing a tabletop exercise.
#[derive(Debug, Clone)]
pub struct PrepareExerciseRequest {
    pub title: String,
    pub scenario: ExerciseScenario,
    pub severity_criteria: Vec<SeverityCriterion>,
    pub roles: ExerciseRoles,
    pub notifications: Vec<NotificationObligation>,
}

#[derive(Debug, Clone)]
pub struct DetectEventRequest {
    pub actor_role: String,
    pub indicators: EventIndicators,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct EscalateRequest {
    pub actor_role: String,
    pub severity: IncidentSeverity,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct PreserveEvidenceRequest {
    pub actor_role: String,
    pub reference: String,
    pub hash: Option<String>,
    pub custody_owner: String,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct ReviewDecisionRequest {
    pub actor_role: String,
    pub approved: bool,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct VerifyServiceRequest {
    pub actor_role: String,
    pub checks: Vec<String>,
    pub passed: bool,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct NotificationHandoffRequest {
    pub actor_role: String,
    pub obligation_id: Uuid,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct LessonRequest {
    pub actor_role: String,
    pub observation: String,
    pub remediation_owner: String,
    pub due_at: DateTime<Utc>,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct EffectivenessRecheckRequest {
    pub actor_role: String,
    pub lesson_id: Uuid,
    pub outcome: RecheckOutcome,
    pub public_summary: String,
    pub restricted_detail: String,
}

#[derive(Debug, Clone)]
pub struct CloseExerciseRequest {
    pub actor_role: String,
    pub public_summary: String,
    pub restricted_detail: String,
}
