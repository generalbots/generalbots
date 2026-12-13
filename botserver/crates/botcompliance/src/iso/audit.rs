//! Internal audit (ISO 27001 9.2) and management review (9.3) tracking.
//!
//! ISO 9001/27001 require a record that can be shown to an auditor, not just a
//! log line. This module owns the rules that make an audit or review record
//! complete: the auditor must be independent of the area being audited, a
//! completed audit needs a conclusion, and a management review needs every
//! required input and at least one decision. Corrective-action closure lives in
//! `corrective`, and the aggregate view in `readiness`.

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
