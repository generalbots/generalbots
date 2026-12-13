//! Joiner, mover and leaver (JML) access lifecycle evidence (#3584).
//!
//! ISO 27001 readiness asks for more than a permission model: an assessor
//! needs to see who authorized each role class, which evidence supports the
//! approval, how often access is reviewed, and what is removed when a person
//! changes duties or leaves. This module keeps that policy map and checks a
//! *synthetic* JML sample against it.
//!
//! Privacy boundary: every value here is an opaque reference. The assessment
//! report carries references, role labels and counts only, never a person's
//! name, e-mail address or the contents of an access grant.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use uuid::Uuid;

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

/// The kind of effective right an approved grant should produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RightKind {
    Application,
    Workspace,
    Integration,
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

/// One role class mapped to its authorizing function and removal obligations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleClassPolicy {
    pub role_class: RoleClass,
    pub authorizing_function: AuthorizingFunction,
    /// Description of the record that must exist, for example an onboarding
    /// ticket or a security approval. The description is a control statement,
    /// not a place to store the record itself.
    pub approval_evidence: String,
    pub review_interval_days: i64,
    pub removal_targets: Vec<RemovalTarget>,
    pub independent_reviewer_required: bool,
    pub accountable_owner_required: bool,
}

/// The approved mapping for every role class. Missing classes are treated as
/// unmapped by [`assess_sample`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LifecycleControlMap {
    pub policies: BTreeMap<RoleClass, RoleClassPolicy>,
}

impl LifecycleControlMap {
    pub fn with_policy(mut self, policy: RoleClassPolicy) -> Self {
        self.policies.insert(policy.role_class, policy);
        self
    }
}

/// The default control map. Intervals follow a common assurance cadence:
/// standard annual, privileged quarterly, emergency monthly and nonhuman
/// every six months.
pub fn default_control_map() -> LifecycleControlMap {
    LifecycleControlMap::default()
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::Standard,
            authorizing_function: AuthorizingFunction::LineManager,
            approval_evidence: "onboarding or transfer record approved by the line manager".to_string(),
            review_interval_days: 365,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
            ],
            independent_reviewer_required: false,
            accountable_owner_required: true,
        })
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::Privileged,
            authorizing_function: AuthorizingFunction::SecurityFunction,
            approval_evidence: "security approval linked to a named role request".to_string(),
            review_interval_days: 90,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
                RemovalTarget::ActiveSession,
                RemovalTarget::ApiCredential,
            ],
            independent_reviewer_required: true,
            accountable_owner_required: true,
        })
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::Emergency,
            authorizing_function: AuthorizingFunction::EmergencyController,
            approval_evidence: "break-glass approval recorded by the incident controller".to_string(),
            review_interval_days: 30,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
                RemovalTarget::ActiveSession,
                RemovalTarget::ApiCredential,
            ],
            independent_reviewer_required: true,
            accountable_owner_required: true,
        })
        .with_policy(RoleClassPolicy {
            role_class: RoleClass::NonHuman,
            authorizing_function: AuthorizingFunction::SystemOwner,
            approval_evidence: "system owner registration naming the accountable role".to_string(),
            review_interval_days: 180,
            removal_targets: vec![
                RemovalTarget::ApplicationAccess,
                RemovalTarget::WorkspaceMembership,
                RemovalTarget::IntegrationGrant,
                RemovalTarget::ApiCredential,
            ],
            independent_reviewer_required: false,
            accountable_owner_required: true,
        })
}

/// An access the authorizer approved for the identity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovedAccess {
    pub reference: String,
    pub kind: RightKind,
}

/// An effective right observed in an application, workspace or integration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectiveAccess {
    pub reference: String,
    pub kind: RightKind,
    pub active: bool,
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

fn finding(code: &str, detail: impl Into<String>) -> LifecycleFinding {
    LifecycleFinding {
        code: code.to_string(),
        detail: detail.into(),
    }
}

fn exception_is_complete(exception: &LifecycleException, as_of: DateTime<Utc>) -> bool {
    !exception.reference.trim().is_empty()
        && !exception.reason.trim().is_empty()
        && exception.remediation_due > as_of
        && exception
            .recheck_evidence
            .as_ref()
            .is_some_and(|value| !value.trim().is_empty())
}

/// Check one synthetic sample against the control map.
///
/// The check covers the parts an assessor can reconcile offline: the role
/// class mapping, the authorizing function, approval and review evidence,
/// reviewer independence, approved-versus-effective rights, outstanding
/// removals and session closure. It does not query a live directory.
pub fn assess_sample(
    sample: &LifecycleSample,
    map: &LifecycleControlMap,
    as_of: DateTime<Utc>,
) -> LifecycleEvidenceReport {
    let mut findings = Vec::new();
    let Some(policy) = map.policies.get(&sample.role_class) else {
        findings.push(finding(
            "role_class_unmapped",
            format!("no control map entry for {}", sample.role_class.label()),
        ));
        return LifecycleEvidenceReport {
            sample_reference: sample.sample_reference.clone(),
            stage: sample.stage,
            status: EvidenceStatus::Gaps,
            owner_role: "unmapped".to_string(),
            review_period_days: 0,
            evidence_reference: sample.evidence_reference.clone(),
            assessed_at: as_of,
            findings,
        };
    };

    if sample.authorizing_function != policy.authorizing_function {
        findings.push(finding(
            "wrong_authorizing_function",
            format!(
                "{} requires {}, sample names {}",
                sample.role_class.label(),
                policy.authorizing_function.label(),
                sample.authorizing_function.label()
            ),
        ));
    }

    if sample.approval_reference.trim().is_empty() {
        findings.push(finding(
            "approval_reference_missing",
            "the sample carries no reference to its approval evidence",
        ));
    }
    if sample.evidence_reference.trim().is_empty() {
        findings.push(finding(
            "evidence_reference_missing",
            "the sample carries no restricted evidence reference",
        ));
    }
    if policy.accountable_owner_required && sample.accountable_owner.trim().is_empty() {
        findings.push(finding(
            "accountable_owner_missing",
            "no accountable owner role is recorded for the access",
        ));
    }

    let exception_recorded = if sample.review_due_at < as_of {
        match &sample.exception {
            Some(exception) if exception_is_complete(exception, as_of) => true,
            Some(_) => {
                findings.push(finding(
                    "exception_incomplete",
                    "the review is overdue and the exception lacks a future remediation date or recheck evidence",
                ));
                false
            }
            None => {
                findings.push(finding(
                    "review_overdue",
                    "the access review is past its due date and no exception is recorded",
                ));
                false
            }
        }
    } else {
        false
    };

    if policy.independent_reviewer_required {
        match &sample.reviewer {
            Some(reviewer) if reviewer.independent_of_subject => {
                if reviewer.reviewer_reference.trim().is_empty() {
                    findings.push(finding(
                        "reviewer_reference_missing",
                        "the independent review has no reviewer reference",
                    ));
                }
            }
            Some(_) => findings.push(finding(
                "reviewer_not_independent",
                "a privileged or emergency grant was reviewed by someone not independent of the subject",
            )),
            None => findings.push(finding(
                "independent_reviewer_missing",
                "a privileged or emergency grant has no independent review evidence",
            )),
        }
    }

    reconcile_rights(sample, &mut findings);
    check_removals(sample, &mut findings);
    check_sessions(sample, &mut findings);

    let has_gap = !findings.is_empty();
    let status = if has_gap {
        EvidenceStatus::Gaps
    } else if exception_recorded {
        EvidenceStatus::ExceptionRecorded
    } else {
        EvidenceStatus::Sufficient
    };

    LifecycleEvidenceReport {
        sample_reference: sample.sample_reference.clone(),
        stage: sample.stage,
        status,
        owner_role: format!("{}_owner", sample.role_class.label()),
        review_period_days: policy.review_interval_days,
        evidence_reference: sample.evidence_reference.clone(),
        assessed_at: as_of,
        findings,
    }
}

fn reconcile_rights(sample: &LifecycleSample, findings: &mut Vec<LifecycleFinding>) {
    let effective: HashMap<&str, &EffectiveAccess> = sample
        .effective_access
        .iter()
        .map(|access| (access.reference.as_str(), access))
        .collect();
    let approved: BTreeSet<&str> = sample
        .approved_access
        .iter()
        .map(|access| access.reference.as_str())
        .collect();

    if sample.stage == LifecycleStage::Mover
        && !sample.removals.iter().any(|removal| removal.required)
    {
        findings.push(finding(
            "mover_removal_unrecorded",
            "a change of duties records no superseded access to remove",
        ));
    }

    for access in &sample.approved_access {
        let Some(observed) = effective.get(access.reference.as_str()) else {
            findings.push(finding(
                "approved_access_not_effective",
                format!(
                    "approved {} right {} is missing from the effective rights",
                    access.kind_label(),
                    access.reference
                ),
            ));
            continue;
        };
        if observed.kind != access.kind {
            findings.push(finding(
                "right_kind_mismatch",
                format!(
                    "right {} was approved as {} but is effective as {}",
                    access.reference,
                    access.kind_label(),
                    observed.kind_label()
                ),
            ));
        }
        if sample.stage == LifecycleStage::Leaver && observed.active {
            findings.push(finding(
                "leaver_access_active",
                format!("leaver still has active right {}", access.reference),
            ));
        }
        if sample.stage != LifecycleStage::Leaver && !observed.active {
            findings.push(finding(
                "approved_access_inactive",
                format!("approved right {} is not active", access.reference),
            ));
        }
    }

    for access in &sample.effective_access {
        if access.active && !approved.contains(access.reference.as_str()) {
            findings.push(finding(
                "effective_access_unapproved",
                format!(
                    "active {} right {} has no matching approval",
                    access.kind_label(),
                    access.reference
                ),
            ));
        }
    }
}

fn check_removals(sample: &LifecycleSample, findings: &mut Vec<LifecycleFinding>) {
    for removal in &sample.removals {
        let required = removal.required || sample.stage == LifecycleStage::Leaver;
        if required && removal.removed_at.is_none() {
            findings.push(finding(
                "removal_outstanding",
                format!(
                    "{} on {} is still present",
                    removal.access_reference,
                    removal.target.label()
                ),
            ));
        }
    }
}

fn check_sessions(sample: &LifecycleSample, findings: &mut Vec<LifecycleFinding>) {
    for session in &sample.sessions {
        let must_close = session.must_close || sample.stage == LifecycleStage::Leaver;
        if must_close && session.closed_at.is_none() {
            findings.push(finding(
                "session_open",
                format!("session {} is still open", session.session_reference),
            ));
        }
    }
}

/// Assess all three stages and reject a package that leaves one out.
pub fn assess_pack(
    samples: &[LifecycleSample],
    map: &LifecycleControlMap,
    as_of: DateTime<Utc>,
) -> LifecycleEvidencePack {
    let reports: Vec<LifecycleEvidenceReport> = samples
        .iter()
        .map(|sample| assess_sample(sample, map, as_of))
        .collect();
    let covered: BTreeSet<LifecycleStage> = samples.iter().map(|sample| sample.stage).collect();
    let mut findings = Vec::new();
    for stage in [
        LifecycleStage::Joiner,
        LifecycleStage::Mover,
        LifecycleStage::Leaver,
    ] {
        if !covered.contains(&stage) {
            findings.push(finding(
                "lifecycle_stage_missing",
                format!("no synthetic {} sample was assessed", stage.label()),
            ));
        }
    }

    let status = if !findings.is_empty()
        || reports
            .iter()
            .any(|report| report.status == EvidenceStatus::Gaps)
    {
        EvidenceStatus::Gaps
    } else if reports
        .iter()
        .any(|report| report.status == EvidenceStatus::ExceptionRecorded)
    {
        EvidenceStatus::ExceptionRecorded
    } else {
        EvidenceStatus::Sufficient
    };

    LifecycleEvidencePack {
        generated_at: as_of,
        covered_stages: covered.into_iter().collect(),
        status,
        reports,
        findings,
    }
}

impl ApprovedAccess {
    fn kind_label(&self) -> &'static str {
        self.kind.label()
    }
}

impl EffectiveAccess {
    fn kind_label(&self) -> &'static str {
        self.kind.label()
    }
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

impl RightKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Application => "application",
            Self::Workspace => "workspace",
            Self::Integration => "integration",
        }
    }
}

/// A synthetic reference helper for tests and dry runs. It returns an opaque
/// value so no personal identifier can enter an evidence record.
pub fn synthetic_reference(prefix: &str) -> String {
    format!("{prefix}-{}", Uuid::new_v4())
}

#[cfg(test)]
#[path = "lifecycle_evidence_tests.rs"]
mod tests;
