//! Findings, observations and corrective-action closure.
//!
//! The two kinds are deliberately not interchangeable:
//!
//! * An **observation** is a note that may improve a control. It can be closed
//!   without a corrective action.
//! * A **nonconformity** is a confirmed failure against a requirement. It must
//!   record the requirement, the restricted evidence reference, the immediate
//!   correction, the cause analysis, a corrective action with an owner role and
//!   target date, and an independent effectiveness test.
//!
//! Closing the source issue is not evidence of correction. [`AuditFinding`]
//! ignores `issue_closed` when deciding whether the finding may close, and an
//! ineffective effectiveness test reopens it.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::{has_text, InternalAuditDefect};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    Observation,
    Nonconformity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingState {
    Open,
    CorrectionInProgress,
    CorrectiveActionInProgress,
    VerificationPending,
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrectiveActionStatus {
    Open,
    Implemented,
    VerifiedEffective,
    Reopened,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffectivenessOutcome {
    Effective,
    Ineffective,
    Inconclusive,
}

/// Independent verification that the corrective action worked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectivenessTest {
    pub method: String,
    pub evidence_ref: String,
    pub verified_on: NaiveDate,
    pub verified_by_role: String,
    pub outcome: EffectivenessOutcome,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorrectiveAction {
    pub action: String,
    pub owner_role: String,
    pub target_date: NaiveDate,
    pub status: CorrectiveActionStatus,
    pub effectiveness_test: Option<EffectivenessTest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nonconformity {
    pub cause_analysis: String,
    pub corrective_action: CorrectiveAction,
}

/// One finding produced by an audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditFinding {
    pub id: String,
    pub audit_id: String,
    pub evidence_ref: String,
    pub requirement: String,
    pub kind: FindingKind,
    pub description: String,
    pub correction: Option<String>,
    pub nonconformity: Option<Nonconformity>,
    pub state: FindingState,
    pub issue_closed: bool,
    pub reopened_count: u32,
    pub opened_on: NaiveDate,
    pub closed_on: Option<NaiveDate>,
}

/// Result of a closure or verification attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FindingTransition {
    pub finding_id: String,
    pub state: FindingState,
    pub reopened: bool,
    pub closed_on: Option<NaiveDate>,
    pub corrective_action_status: Option<CorrectiveActionStatus>,
}

impl AuditFinding {
    pub fn validate(&self) -> Vec<InternalAuditDefect> {
        let mut defects = Vec::new();
        if !has_text(&self.id) {
            defects.push(InternalAuditDefect::new(
                "",
                "finding.id",
                "finding id is required",
            ));
        }
        if !has_text(&self.audit_id) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.audit_id",
                "the source audit is required",
            ));
        }
        if !has_text(&self.evidence_ref) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.evidence_ref",
                "a restricted evidence reference is required",
            ));
        }
        if !has_text(&self.requirement) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.requirement",
                "the requirement under review is required",
            ));
        }
        if !has_text(&self.description) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.description",
                "the finding description is required",
            ));
        }

        match self.kind {
            FindingKind::Observation => self.validate_observation(&mut defects),
            FindingKind::Nonconformity => self.validate_nonconformity(&mut defects),
        }

        if self.state == FindingState::Closed && self.closed_on.is_none() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.closed_on",
                "a closed finding must record its closure date",
            ));
        }
        defects
    }

    fn validate_observation(&self, defects: &mut Vec<InternalAuditDefect>) {
        if self.nonconformity.is_some() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.nonconformity",
                "an observation must not carry a nonconformity record",
            ));
        }
        if self.correction.is_some() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.correction",
                "an observation is closed by noting it, not by a correction record",
            ));
        }
    }

    fn validate_nonconformity(&self, defects: &mut Vec<InternalAuditDefect>) {
        if !self.correction.as_deref().is_some_and(has_text) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.correction",
                "a nonconformity must record the immediate correction",
            ));
        }
        let Some(nonconformity) = &self.nonconformity else {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "finding.nonconformity",
                "a nonconformity requires cause analysis and a corrective action",
            ));
            return;
        };
        if !has_text(&nonconformity.cause_analysis) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "nonconformity.cause_analysis",
                "cause analysis is required",
            ));
        }
        let action = &nonconformity.corrective_action;
        if !has_text(&action.action) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "corrective_action.action",
                "the corrective action is required",
            ));
        }
        if !has_text(&action.owner_role) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "corrective_action.owner_role",
                "the corrective action needs an owner role",
            ));
        }
        if action.target_date < self.opened_on {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "corrective_action.target_date",
                "the target date must not precede the finding",
            ));
        }
        if let Some(test) = &action.effectiveness_test {
            if !has_text(&test.method) || !has_text(&test.evidence_ref) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "effectiveness_test",
                    "the effectiveness test needs a method and evidence reference",
                ));
            }
            if !has_text(&test.verified_by_role) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "effectiveness_test.verified_by_role",
                    "the effectiveness test needs a verifier role",
                ));
            }
            if test.verified_on < self.opened_on {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "effectiveness_test.verified_on",
                    "verification cannot predate the finding",
                ));
            }
            if test
                .verified_by_role
                .trim()
                .eq_ignore_ascii_case(action.owner_role.trim())
            {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "effectiveness_test.verified_by_role",
                    "the action owner cannot verify their own corrective action",
                ));
            }
            if self.state == FindingState::Closed && test.outcome != EffectivenessOutcome::Effective
            {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "finding.state",
                    "a nonconformity can close only on an effective verification",
                ));
            }
        } else if self.state == FindingState::Closed {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "effectiveness_test",
                "a closed nonconformity needs an effectiveness test",
            ));
        }
    }

    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }

    /// Close an observation without inventing a corrective action.
    pub fn close_observation(
        &mut self,
        closed_on: NaiveDate,
    ) -> Result<FindingTransition, Vec<InternalAuditDefect>> {
        if self.kind != FindingKind::Observation {
            return Err(vec![InternalAuditDefect::new(
                &self.id,
                "finding.kind",
                "only an observation can close without a corrective action",
            )]);
        }
        if self.state == FindingState::Closed {
            return Err(vec![InternalAuditDefect::new(
                &self.id,
                "finding.state",
                "the observation is already closed",
            )]);
        }
        let defects = self.validate();
        if !defects.is_empty() {
            return Err(defects);
        }
        self.state = FindingState::Closed;
        self.closed_on = Some(closed_on);
        Ok(FindingTransition {
            finding_id: self.id.clone(),
            state: self.state,
            reopened: false,
            closed_on: self.closed_on,
            corrective_action_status: None,
        })
    }

    /// Record the independent effectiveness test of a nonconformity.
    ///
    /// An ineffective result reopens the finding and increments
    /// `reopened_count`; an inconclusive result keeps it awaiting verification.
    /// `issue_closed` is never read here: issue closure cannot substitute for a
    /// verified correction.
    pub fn verify_effectiveness(
        &mut self,
        test: EffectivenessTest,
    ) -> Result<FindingTransition, Vec<InternalAuditDefect>> {
        if self.kind != FindingKind::Nonconformity {
            return Err(vec![InternalAuditDefect::new(
                &self.id,
                "finding.kind",
                "an observation does not have a corrective action to verify",
            )]);
        }
        if self.state == FindingState::Closed {
            return Err(vec![InternalAuditDefect::new(
                &self.id,
                "finding.state",
                "the finding is already closed; reopen it before re-verifying",
            )]);
        }

        let mut defects = self.validate();
        if test.verified_by_role.trim().is_empty() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "effectiveness_test.verified_by_role",
                "the effectiveness test needs a verifier role",
            ));
        }
        if let Some(nonconformity) = &self.nonconformity {
            if test
                .verified_by_role
                .trim()
                .eq_ignore_ascii_case(nonconformity.corrective_action.owner_role.trim())
            {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "effectiveness_test.verified_by_role",
                    "the action owner cannot verify their own corrective action",
                ));
            }
        }
        if !defects.is_empty() {
            return Err(defects);
        }

        let Some(nonconformity) = &mut self.nonconformity else {
            return Err(vec![InternalAuditDefect::new(
                &self.id,
                "finding.nonconformity",
                "a nonconformity requires a corrective action",
            )]);
        };
        let action = &mut nonconformity.corrective_action;
        action.effectiveness_test = Some(test.clone());

        match test.outcome {
            EffectivenessOutcome::Effective => {
                action.status = CorrectiveActionStatus::VerifiedEffective;
                self.state = FindingState::Closed;
                self.closed_on = Some(test.verified_on);
            }
            EffectivenessOutcome::Ineffective => {
                action.status = CorrectiveActionStatus::Reopened;
                self.state = FindingState::Open;
                self.closed_on = None;
                self.reopened_count = self.reopened_count.saturating_add(1);
            }
            EffectivenessOutcome::Inconclusive => {
                action.status = CorrectiveActionStatus::Implemented;
                self.state = FindingState::VerificationPending;
                self.closed_on = None;
            }
        }

        Ok(FindingTransition {
            finding_id: self.id.clone(),
            state: self.state,
            reopened: test.outcome == EffectivenessOutcome::Ineffective,
            closed_on: self.closed_on,
            corrective_action_status: Some(action.status),
        })
    }
}

#[cfg(test)]
#[path = "findings_tests.rs"]
mod tests;
