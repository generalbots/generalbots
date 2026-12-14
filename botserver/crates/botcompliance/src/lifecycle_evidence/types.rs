use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The class of access being authorized. The class decides approval evidence,
/// review cadence and reviewer independence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoleClass {
    Standard,
    Privileged,
    Emergency,
    NonHuman,
}

impl RoleClass {
    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Privileged => "privileged",
            Self::Emergency => "emergency",
            Self::NonHuman => "non_human",
        }
    }
}

/// Who must authorize access for this class of identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorizingFunction {
    HrOnboarding,
    LineManager,
    DepartmentHead,
    SecurityFunction,
    SystemOwner,
    EmergencyController,
}

impl AuthorizingFunction {
    pub fn label(self) -> &'static str {
        match self {
            Self::HrOnboarding => "hr_onboarding",
            Self::LineManager => "line_manager",
            Self::DepartmentHead => "department_head",
            Self::SecurityFunction => "security_function",
            Self::SystemOwner => "system_owner",
            Self::EmergencyController => "emergency_controller",
        }
    }
}

/// The place an access must be removed from when it is superseded or the
/// identity leaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RemovalTarget {
    ApplicationAccess,
    WorkspaceMembership,
    IntegrationGrant,
    ActiveSession,
    ApiCredential,
}

impl RemovalTarget {
    pub fn label(self) -> &'static str {
        match self {
            Self::ApplicationAccess => "application_access",
            Self::WorkspaceMembership => "workspace_membership",
            Self::IntegrationGrant => "integration_grant",
            Self::ActiveSession => "active_session",
            Self::ApiCredential => "api_credential",
        }
    }
}

/// The kind of effective right an approved grant should produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RightKind {
    Application,
    Workspace,
    Integration,
}

impl RightKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Application => "application",
            Self::Workspace => "workspace",
            Self::Integration => "integration",
        }
    }
}

/// The JML stage of one sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleStage {
    Joiner,
    Mover,
    Leaver,
}

impl LifecycleStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::Joiner => "joiner",
            Self::Mover => "mover",
            Self::Leaver => "leaver",
        }
    }
}

/// Whether the subject is an employee, a contractor or a nonhuman identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentityKind {
    Employee,
    Contractor,
    ServiceIdentity,
}

/// An access the authorizer approved for the identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovedAccess {
    pub reference: String,
    pub kind: RightKind,
}

impl ApprovedAccess {
    pub fn kind_label(&self) -> &'static str {
        self.kind.label()
    }
}

/// An effective right observed in an application, workspace or integration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectiveAccess {
    pub reference: String,
    pub kind: RightKind,
    pub active: bool,
}

impl EffectiveAccess {
    pub fn kind_label(&self) -> &'static str {
        self.kind.label()
    }
}

/// A superseded access that must be removed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessRemoval {
    pub access_reference: String,
    pub target: RemovalTarget,
    pub required: bool,
    pub removed_at: Option<DateTime<Utc>>,
}

/// A session that must be closed at the end of the stage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionClosure {
    pub session_reference: String,
    pub must_close: bool,
    pub closed_at: Option<DateTime<Utc>>,
}

/// The independent review performed for a privileged or emergency grant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewEvidence {
    pub reviewer_reference: String,
    pub independent_of_subject: bool,
    pub reviewed_at: DateTime<Utc>,
}

/// A documented exception with a remediation date and recheck evidence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleException {
    pub reference: String,
    pub reason: String,
    pub remediation_due: DateTime<Utc>,
    pub recheck_evidence: Option<String>,
}

/// One synthetic JML sample. Values are references only.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleSample {
    pub sample_reference: String,
    pub stage: LifecycleStage,
    pub identity_kind: IdentityKind,
    pub role_class: RoleClass,
    pub authorizing_function: AuthorizingFunction,
    pub approval_reference: String,
    pub approved_at: DateTime<Utc>,
    pub review_due_at: DateTime<Utc>,
    pub accountable_owner: String,
    pub approved_access: Vec<ApprovedAccess>,
    pub effective_access: Vec<EffectiveAccess>,
    pub removals: Vec<AccessRemoval>,
    pub sessions: Vec<SessionClosure>,
    pub reviewer: Option<ReviewEvidence>,
    pub exception: Option<LifecycleException>,
    pub evidence_reference: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LifecycleFinding {
    pub code: String,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceStatus {
    Sufficient,
    ExceptionRecorded,
    Gaps,
}

impl EvidenceStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sufficient => "sufficient",
            Self::ExceptionRecorded => "exception_recorded",
            Self::Gaps => "gaps",
        }
    }
}

/// The restricted evidence record an assessor can attach to a control.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleEvidenceReport {
    pub sample_reference: String,
    pub stage: LifecycleStage,
    pub status: EvidenceStatus,
    pub owner_role: String,
    pub review_period_days: i64,
    pub evidence_reference: String,
    pub assessed_at: DateTime<Utc>,
    pub findings: Vec<LifecycleFinding>,
}

impl LifecycleEvidenceReport {
    pub fn is_sufficient(&self) -> bool {
        self.status == EvidenceStatus::Sufficient
    }
}

/// The combined package. A package with a missing stage cannot claim to cover
/// the full lifecycle even when every supplied sample is clean.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleEvidencePack {
    pub generated_at: DateTime<Utc>,
    pub covered_stages: Vec<LifecycleStage>,
    pub status: EvidenceStatus,
    pub reports: Vec<LifecycleEvidenceReport>,
    pub findings: Vec<LifecycleFinding>,
}

impl LifecycleEvidencePack {
    pub fn is_sufficient(&self) -> bool {
        self.status == EvidenceStatus::Sufficient
    }
}
