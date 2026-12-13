//! ISO 10.2 corrective-action closure and the issue-closure gate.
//!
//! A corrective action cannot be closed by its owner, without a root cause, a
//! planned action, an evidence reference or a recorded effectiveness check. The
//! same independence rule applies to the issue API: the assignee cannot verify
//! and close their own issue.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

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
            CorrectionStatus::Open
                | CorrectionStatus::InProgress
                | CorrectionStatus::PendingVerification
        ) && self.due_date.is_some_and(|due| due < as_of)
    }

    pub fn is_open(&self) -> bool {
        matches!(
            self.status,
            CorrectionStatus::Open
                | CorrectionStatus::InProgress
                | CorrectionStatus::PendingVerification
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
