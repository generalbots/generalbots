//! Internal audit, management review and corrective-action tracking.
//!
//! ISO 9001/27001 clauses 9.2 (internal audit), 9.3 (management review) and
//! 10.2 (nonconformity and corrective action) all require a record that can be
//! shown to an auditor, not just a log line. This module owns the rules that
//! make a record closable: the auditor must be independent of the area being
//! audited, a completed audit needs a conclusion, a management review needs its
//! required inputs and decisions, and a corrective action can only be closed
//! after an independent effectiveness check with evidence.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditStatus {
    Planned,
    InProgress,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditBlocker {
    AlreadyCompleted,
    Cancelled,
    AuditorNotIndependent,
    MissingConclusion,
}

impl AuditBlocker {
    pub fn message(&self) -> String {
        match self {
            Self::AlreadyCompleted => "the audit is already completed".to_string(),
            Self::Cancelled => "a cancelled audit cannot be completed".to_string(),
            Self::AuditorNotIndependent => {
                "the auditor must not be the owner of the audited area".to_string()
            }
            Self::MissingConclusion => "a completed audit needs a conclusion".to_string(),
        }
    }
}

/// One planned or performed internal audit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InternalAudit {
    pub id: Uuid,
    pub title: String,
    pub scope: String,
    pub auditor_id: Uuid,
    pub auditee_owner_id: Uuid,
    pub planned_date: NaiveDate,
    pub performed_at: Option<DateTime<Utc>>,
    pub status: AuditStatus,
    pub conclusion: Option<String>,
}

impl InternalAudit {
    pub fn new(
        title: String,
        scope: String,
        auditor_id: Uuid,
        auditee_owner_id: Uuid,
        planned_date: NaiveDate,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            title,
            scope,
            auditor_id,
            auditee_owner_id,
            planned_date,
            performed_at: None,
            status: AuditStatus::Planned,
            conclusion: None,
        }
    }

    /// Mark the audit performed. Independence is checked here, not only when
    /// the record is created, so reassigning the auditor cannot bypass it.
    pub fn complete(
        &mut self,
        performed_at: DateTime<Utc>,
        conclusion: &str,
    ) -> Result<(), Vec<AuditBlocker>> {
        let mut blockers = Vec::new();
        if self.status == AuditStatus::Completed {
            blockers.push(AuditBlocker::AlreadyCompleted);
        }
        if self.status == AuditStatus::Cancelled {
            blockers.push(AuditBlocker::Cancelled);
        }
        if self.auditor_id == self.auditee_owner_id {
            blockers.push(AuditBlocker::AuditorNotIndependent);
        }
        if conclusion.trim().is_empty() {
            blockers.push(AuditBlocker::MissingConclusion);
        }
        if !blockers.is_empty() {
            return Err(blockers);
        }

        self.performed_at = Some(performed_at);
        self.status = AuditStatus::Completed;
        self.conclusion = Some(conclusion.trim().to_string());
        Ok(())
    }

    /// A planned audit whose date has passed and that is still not completed.
    pub fn is_overdue(&self, as_of: NaiveDate) -> bool {
        matches!(self.status, AuditStatus::Planned | AuditStatus::InProgress)
            && self.planned_date < as_of
    }

    /// A completed audit must retain an independent auditor and a conclusion.
    pub fn is_well_formed(&self) -> bool {
        self.status != AuditStatus::Completed
            || (self.auditor_id != self.auditee_owner_id
                && self
                    .conclusion
                    .as_deref()
                    .is_some_and(|conclusion| !conclusion.trim().is_empty()))
    }
}

/// The inputs ISO 9.3.2 requires a management review to consider.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewInputs {
    pub audit_results: bool,
    pub corrective_action_status: bool,
    pub risk_status: bool,
    pub objectives: bool,
    pub interested_parties: bool,
}

impl ReviewInputs {
    pub fn missing_required(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        if !self.audit_results {
            missing.push("audit_results");
        }
        if !self.corrective_action_status {
            missing.push("corrective_action_status");
        }
        if !self.risk_status {
            missing.push("risk_status");
        }
        if !self.objectives {
            missing.push("objectives");
        }
        if !self.interested_parties {
            missing.push("interested_parties");
        }
        missing
    }

    pub fn is_complete(&self) -> bool {
        self.missing_required().is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStatus {
    Planned,
    Completed,
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewBlocker {
    AlreadyCompleted,
    Cancelled,
    MissingChair,
    MissingInputs(Vec<String>),
    MissingDecisions,
}

impl ReviewBlocker {
    pub fn message(&self) -> String {
        match self {
            Self::AlreadyCompleted => "the review is already completed".to_string(),
            Self::Cancelled => "a cancelled review cannot be completed".to_string(),
            Self::MissingChair => "a completed review needs a chair".to_string(),
            Self::MissingInputs(missing) => {
                format!("required review inputs are missing: {}", missing.join(", "))
            }
            Self::MissingDecisions => "a completed review needs at least one decision".to_string(),
        }
    }
}

/// One management review meeting.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManagementReview {
    pub id: Uuid,
    pub planned_date: NaiveDate,
    pub held_at: Option<DateTime<Utc>>,
    pub chair_id: Option<Uuid>,
    pub inputs: ReviewInputs,
    pub decisions: Vec<String>,
    pub status: ReviewStatus,
}

impl ManagementReview {
    pub fn new(planned_date: NaiveDate, chair_id: Option<Uuid>) -> Self {
        Self {
            id: Uuid::new_v4(),
            planned_date,
            held_at: None,
            chair_id,
            inputs: ReviewInputs::default(),
            decisions: Vec::new(),
            status: ReviewStatus::Planned,
        }
    }

    pub fn complete(
        &mut self,
        held_at: DateTime<Utc>,
        inputs: ReviewInputs,
        decisions: Vec<String>,
    ) -> Result<(), Vec<ReviewBlocker>> {
        let mut blockers = Vec::new();
        if self.status == ReviewStatus::Completed {
            blockers.push(ReviewBlocker::AlreadyCompleted);
        }
        if self.status == ReviewStatus::Cancelled {
            blockers.push(ReviewBlocker::Cancelled);
        }
        if self.chair_id.is_none() {
            blockers.push(ReviewBlocker::MissingChair);
        }
        let missing = inputs.missing_required();
        if !missing.is_empty() {
            blockers.push(ReviewBlocker::MissingInputs(
                missing.into_iter().map(str::to_string).collect(),
            ));
        }
        if decisions.iter().all(|decision| decision.trim().is_empty()) {
            blockers.push(ReviewBlocker::MissingDecisions);
        }
        if !blockers.is_empty() {
            return Err(blockers);
        }

        self.held_at = Some(held_at);
        self.inputs = inputs;
        self.decisions = decisions;
        self.status = ReviewStatus::Completed;
        Ok(())
    }

    pub fn is_overdue(&self, as_of: NaiveDate) -> bool {
        self.status == ReviewStatus::Planned && self.planned_date < as_of
    }

    pub fn is_well_formed(&self) -> bool {
        self.status != ReviewStatus::Completed
            || (self.chair_id.is_some()
                && self.inputs.is_complete()
                && self.decisions.iter().any(|decision| !decision.trim().is_empty()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionSource {
    InternalAudit,
    ManagementReview,
    Incident,
    Nonconformity,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionStatus {
    Open,
    InProgress,
    PendingVerification,
    Closed,
    Cancelled,
}

impl CorrectionStatus {
    /// Map the labels the issue API already stores onto the corrective-action
    /// lifecycle. `resolved` is not closure: a resolver still has to verify it.
    pub fn from_stored(status: &str) -> Self {
        match status.trim().to_ascii_lowercase().as_str() {
            "closed" => Self::Closed,
            "resolved" | "pending_verification" => Self::PendingVerification,
            "in_progress" => Self::InProgress,
            "cancelled" | "canceled" => Self::Cancelled,
            _ => Self::Open,
        }
    }
}

/// Evidence that a corrective action worked, recorded by someone other than
/// the action's owner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosureEvidence {
    pub verified_by: Uuid,
    pub verified_at: DateTime<Utc>,
    pub evidence_reference: String,
    pub effectiveness_checked: bool,
}

/// A corrective action and the evidence that allows it to be closed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrectiveAction {
    pub id: Uuid,
    pub source: CorrectionSource,
    /// The internal audit or management review this action came from.
    pub source_check_id: Option<Uuid>,
    pub description: String,
    pub root_cause: String,
    pub planned_action: String,
    pub owner_id: Option<Uuid>,
    pub due_date: Option<NaiveDate>,
    pub status: CorrectionStatus,
    pub closure: Option<ClosureEvidence>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosureBlocker {
    WrongStatus,
    MissingOwner,
    MissingRootCause,
    MissingPlannedAction,
    MissingEvidence,
    MissingEffectivenessCheck,
    SelfVerification,
}

impl ClosureBlocker {
    pub fn message(&self) -> String {
        match self {
            Self::WrongStatus => {
                "the action must be pending verification before it can be closed".to_string()
            }
            Self::MissingOwner => "a corrective action needs an owner".to_string(),
            Self::MissingRootCause => "a corrective action needs a root cause".to_string(),
            Self::MissingPlannedAction => "a corrective action needs a planned action".to_string(),
            Self::MissingEvidence => "closing needs an evidence reference".to_string(),
            Self::MissingEffectivenessCheck => {
                "closing needs a recorded effectiveness check".to_string()
            }
            Self::SelfVerification => {
                "the owner cannot verify their own corrective action".to_string()
            }
        }
    }
}

impl CorrectiveAction {
    /// The ISO 10.2 closure gate. Every blocker is returned at once so a
    /// reviewer sees the whole gap list instead of fixing one item per attempt.
    pub fn closure_blockers(&self) -> Vec<ClosureBlocker> {
        let mut blockers = Vec::new();
        if self.status != CorrectionStatus::PendingVerification {
            blockers.push(ClosureBlocker::WrongStatus);
        }
        if self.owner_id.is_none() {
            blockers.push(ClosureBlocker::MissingOwner);
        }
        if self.root_cause.trim().is_empty() {
            blockers.push(ClosureBlocker::MissingRootCause);
        }
        if self.planned_action.trim().is_empty() {
            blockers.push(ClosureBlocker::MissingPlannedAction);
        }
        match &self.closure {
            None => blockers.push(ClosureBlocker::MissingEvidence),
            Some(evidence) => {
                if evidence.evidence_reference.trim().is_empty() {
                    blockers.push(ClosureBlocker::MissingEvidence);
                }
                if !evidence.effectiveness_checked {
                    blockers.push(ClosureBlocker::MissingEffectivenessCheck);
                }
                if Some(evidence.verified_by) == self.owner_id {
                    blockers.push(ClosureBlocker::SelfVerification);
                }
            }
        }
        blockers
    }

    pub fn can_close(&self) -> bool {
        self.closure_blockers().is_empty()
    }

    pub fn is_overdue(&self, as_of: NaiveDate) -> bool {
        matches!(
            self.status,
            CorrectionStatus::Open | CorrectionStatus::InProgress | CorrectionStatus::PendingVerification
        ) && self.due_date.is_some_and(|due| due < as_of)
    }

    pub fn is_open(&self) -> bool {
        matches!(
            self.status,
            CorrectionStatus::Open | CorrectionStatus::InProgress | CorrectionStatus::PendingVerification
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueClosureBlocker {
    MissingResolutionNotes,
    MissingVerifier,
    SelfVerification,
}

impl IssueClosureBlocker {
    pub fn message(&self) -> String {
        match self {
            Self::MissingResolutionNotes => {
                "closing an issue needs resolution notes as evidence".to_string()
            }
            Self::MissingVerifier => "closing an issue needs the verifier's identity".to_string(),
            Self::SelfVerification => {
                "the assignee cannot verify and close their own issue".to_string()
            }
        }
    }
}

/// Gate applied to `PUT /api/compliance/issues/:id` when a caller asks for
/// `resolved` or `closed`. The issue table has no separate verifier field in
/// the request, so the verifier is the authenticated principal.
pub fn validate_issue_closure(
    assignee: Option<Uuid>,
    verifier: Option<Uuid>,
    resolution_notes: Option<&str>,
    requested_status: &str,
) -> Result<(), Vec<IssueClosureBlocker>> {
    if !matches!(requested_status, "resolved" | "closed") {
        return Ok(());
    }

    let mut blockers = Vec::new();
    if resolution_notes.is_none_or(|notes| notes.trim().is_empty()) {
        blockers.push(IssueClosureBlocker::MissingResolutionNotes);
    }
    match verifier {
        None => blockers.push(IssueClosureBlocker::MissingVerifier),
        Some(verifier) if Some(verifier) == assignee => {
            blockers.push(IssueClosureBlocker::SelfVerification)
        }
        Some(_) => {}
    }
    if blockers.is_empty() {
        Ok(())
    } else {
        Err(blockers)
    }
}

/// Readiness view over the three ISO records.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadinessReport {
    pub as_of: NaiveDate,
    pub total_audits: usize,
    pub audits_completed: usize,
    pub audits_overdue: usize,
    pub total_reviews: usize,
    pub reviews_completed: usize,
    pub reviews_overdue: usize,
    pub open_findings: usize,
    pub corrective_actions_open: usize,
    pub corrective_actions_overdue: usize,
    pub corrective_actions_pending_verification: usize,
    pub corrective_actions_closed: usize,
    pub closure_rate: f64,
    pub blockers: Vec<String>,
    pub ready: bool,
}

/// Assess the records that a certification auditor would ask for.
pub fn assess_readiness(
    audits: &[InternalAudit],
    reviews: &[ManagementReview],
    actions: &[CorrectiveAction],
    as_of: NaiveDate,
) -> ReadinessReport {
    let audits_completed = audits
        .iter()
        .filter(|audit| audit.status == AuditStatus::Completed)
        .count();
    let audits_overdue = audits.iter().filter(|audit| audit.is_overdue(as_of)).count();
    let reviews_completed = reviews
        .iter()
        .filter(|review| review.status == ReviewStatus::Completed)
        .count();
    let reviews_overdue = reviews.iter().filter(|review| review.is_overdue(as_of)).count();

    let open_findings = actions
        .iter()
        .filter(|action| action.source_check_id.is_some() && action.is_open())
        .count();
    let corrective_actions_open = actions.iter().filter(|action| action.is_open()).count();
    let corrective_actions_overdue = actions
        .iter()
        .filter(|action| action.is_overdue(as_of))
        .count();
    let corrective_actions_pending_verification = actions
        .iter()
        .filter(|action| action.status == CorrectionStatus::PendingVerification)
        .count();
    let corrective_actions_closed = actions
        .iter()
        .filter(|action| action.status == CorrectionStatus::Closed)
        .count();

    let relevant_actions = actions.len();
    let closure_rate = if relevant_actions == 0 {
        0.0
    } else {
        corrective_actions_closed as f64 / relevant_actions as f64
    };

    let mut blockers = Vec::new();
    if audits.is_empty() {
        blockers.push("no internal audit has been recorded".to_string());
    }
    if reviews.is_empty() {
        blockers.push("no management review has been recorded".to_string());
    }
    if audits_overdue > 0 {
        blockers.push(format!("{audits_overdue} internal audit(s) are overdue"));
    }
    if reviews_overdue > 0 {
        blockers.push(format!("{reviews_overdue} management review(s) are overdue"));
    }
    for audit in audits {
        if !audit.is_well_formed() {
            blockers.push(format!(
                "audit '{}' is completed without an independent auditor and conclusion",
                audit.title
            ));
        }
    }
    for review in reviews {
        if !review.is_well_formed() {
            blockers.push(format!(
                "management review {} is completed without its required inputs or decisions",
                review.id
            ));
        }
    }
    if corrective_actions_overdue > 0 {
        blockers.push(format!(
            "{corrective_actions_overdue} corrective action(s) are overdue"
        ));
    }
    if corrective_actions_pending_verification > 0 {
        blockers.push(format!(
            "{corrective_actions_pending_verification} corrective action(s) still need verification"
        ));
    }
    let unjustified_findings = actions
        .iter()
        .filter(|action| {
            action.source_check_id.is_some()
                && action.is_open()
                && (action.owner_id.is_none() || action.due_date.is_none())
        })
        .count();
    if unjustified_findings > 0 {
        blockers.push(format!(
            "{unjustified_findings} open finding(s) have no owner or due date"
        ));
    }

    ReadinessReport {
        as_of,
        total_audits: audits.len(),
        audits_completed,
        audits_overdue,
        total_reviews: reviews.len(),
        reviews_completed,
        reviews_overdue,
        open_findings,
        corrective_actions_open,
        corrective_actions_overdue,
        corrective_actions_pending_verification,
        corrective_actions_closed,
        closure_rate,
        ready: blockers.is_empty(),
        blockers,
    }
}
