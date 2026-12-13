//! Management review inputs, private retention and aggregate reporting.
//!
//! ISO/IEC 27001 clause 9.3 expects top management to review objectives,
//! trends, overdue risks, suppliers, incidents, audit results, staffing and
//! changes in scope. Decisions, resource commitments and the next review are
//! private records; only the aggregate completion counts below leave the audit
//! team.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::{has_text, InternalAuditDefect};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewInputs {
    pub objectives: String,
    pub trends: String,
    pub overdue_risks: String,
    pub supplier_assurance: String,
    pub incidents: String,
    pub audit_results: String,
    pub staffing: String,
    pub scope_changes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewDecision {
    pub id: String,
    pub text: String,
    pub owner_role: String,
    pub due_date: NaiveDate,
    pub completed_on: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceCommitment {
    pub id: String,
    pub resource: String,
    pub owner_role: String,
    pub due_date: NaiveDate,
    pub completed_on: Option<NaiveDate>,
}

/// One management review record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagementReview {
    pub id: String,
    pub organization: String,
    pub period_start: NaiveDate,
    pub period_end: NaiveDate,
    pub scheduled_on: NaiveDate,
    pub held_on: Option<NaiveDate>,
    pub chair_role: String,
    pub inputs: ReviewInputs,
    pub decisions: Vec<ReviewDecision>,
    pub resource_commitments: Vec<ResourceCommitment>,
    pub next_review_on: Option<NaiveDate>,
    /// Restricted reference to the private minutes and decision record.
    pub private_retention_ref: String,
}

/// Aggregate completion status that is safe to share. It intentionally has no
/// decision text, owner, evidence reference or review date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManagementReviewSummary {
    pub review_id: String,
    pub held: bool,
    pub decisions_total: usize,
    pub decisions_complete: usize,
    pub commitments_total: usize,
    pub commitments_complete: usize,
    pub completion_percent: u64,
}

impl ManagementReview {
    pub fn validate(&self) -> Vec<InternalAuditDefect> {
        let mut defects = Vec::new();
        if !has_text(&self.id) {
            defects.push(InternalAuditDefect::new(
                "",
                "review.id",
                "management review id is required",
            ));
        }
        if !has_text(&self.organization) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "review.organization",
                "the reviewed organization is required",
            ));
        }
        if !has_text(&self.chair_role) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "review.chair_role",
                "the chair role is required",
            ));
        }
        if self.period_start > self.period_end {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "review.period_end",
                "the review period must not end before it starts",
            ));
        }
        if self.scheduled_on < self.period_start || self.scheduled_on > self.period_end {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "review.scheduled_on",
                "the scheduled review must fit inside the review period",
            ));
        }
        if let Some(held_on) = self.held_on {
            if held_on < self.period_start || held_on > self.period_end {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.held_on",
                    "the held review must fit inside the review period",
                ));
            }
            match self.next_review_on {
                Some(next) if next > held_on => {}
                Some(_) => defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.next_review_on",
                    "the next review must be after this review",
                )),
                None => defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.next_review_on",
                    "a held review must schedule the next review",
                )),
            }
        }
        if !has_text(&self.private_retention_ref) {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "review.private_retention_ref",
                "the private minutes reference is required",
            ));
        }

        let inputs = [
            ("objectives", &self.inputs.objectives),
            ("trends", &self.inputs.trends),
            ("overdue_risks", &self.inputs.overdue_risks),
            ("supplier_assurance", &self.inputs.supplier_assurance),
            ("incidents", &self.inputs.incidents),
            ("audit_results", &self.inputs.audit_results),
            ("staffing", &self.inputs.staffing),
            ("scope_changes", &self.inputs.scope_changes),
        ];
        for (field, value) in inputs {
            if !has_text(value) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    &format!("inputs.{field}"),
                    "every management review input must be recorded",
                ));
            }
        }

        if self.decisions.is_empty() {
            defects.push(InternalAuditDefect::new(
                &self.id,
                "review.decisions",
                "a held review must record at least one decision",
            ));
        }
        let mut decision_ids: Vec<&str> = Vec::new();
        for decision in &self.decisions {
            if !has_text(&decision.id) || !has_text(&decision.text) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.decisions",
                    "every decision needs an id and text",
                ));
            }
            if !has_text(&decision.owner_role) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.decisions",
                    "every decision needs an owner role",
                ));
            }
            if decision.due_date < self.period_start {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.decisions",
                    "a decision due date must not precede the review period",
                ));
            }
            if decision_ids.contains(&decision.id.as_str()) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.decisions",
                    "decision ids must be unique",
                ));
            } else {
                decision_ids.push(&decision.id);
            }
        }

        let mut commitment_ids: Vec<&str> = Vec::new();
        for commitment in &self.resource_commitments {
            if !has_text(&commitment.id) || !has_text(&commitment.resource) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.resource_commitments",
                    "every commitment needs an id and a resource",
                ));
            }
            if !has_text(&commitment.owner_role) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.resource_commitments",
                    "every commitment needs an owner role",
                ));
            }
            if commitment.due_date < self.period_start {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.resource_commitments",
                    "a commitment due date must not precede the review period",
                ));
            }
            if commitment_ids.contains(&commitment.id.as_str()) {
                defects.push(InternalAuditDefect::new(
                    &self.id,
                    "review.resource_commitments",
                    "commitment ids must be unique",
                ));
            } else {
                commitment_ids.push(&commitment.id);
            }
        }

        defects
    }

    pub fn is_valid(&self) -> bool {
        self.validate().is_empty()
    }

    /// Aggregate completion that may be shared. No free text, owner, evidence
    /// reference or next-review date is copied out.
    pub fn shareable_summary(&self) -> ManagementReviewSummary {
        let decisions_total = self.decisions.len();
        let decisions_complete = self
            .decisions
            .iter()
            .filter(|decision| decision.completed_on.is_some())
            .count();
        let commitments_total = self.resource_commitments.len();
        let commitments_complete = self
            .resource_commitments
            .iter()
            .filter(|commitment| commitment.completed_on.is_some())
            .count();
        let total = decisions_total + commitments_total;
        let complete = decisions_complete + commitments_complete;
        let completion_percent = if total == 0 {
            100
        } else {
            ((complete * 100) / total) as u64
        };

        ManagementReviewSummary {
            review_id: self.id.clone(),
            held: self.held_on.is_some(),
            decisions_total,
            decisions_complete,
            commitments_total,
            commitments_complete,
            completion_percent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
    }

    fn valid_review() -> ManagementReview {
        ManagementReview {
            id: "MR-2027-01".to_string(),
            organization: "Example Org".to_string(),
            period_start: date(2027, 1, 1),
            period_end: date(2027, 6, 30),
            scheduled_on: date(2027, 7, 15),
            held_on: Some(date(2027, 7, 15)),
            chair_role: "chief information security officer".to_string(),
            inputs: ReviewInputs {
                objectives: "security objectives reviewed".to_string(),
                trends: "incident trend improved".to_string(),
                overdue_risks: "two risks overdue".to_string(),
                supplier_assurance: "supplier reviews current".to_string(),
                incidents: "one severity-2 incident".to_string(),
                audit_results: "internal audit report".to_string(),
                staffing: "one open security role".to_string(),
                scope_changes: "desktop edition added".to_string(),
            },
            decisions: vec![ReviewDecision {
                id: "DEC-001".to_string(),
                text: "Fund identity workflow change".to_string(),
                owner_role: "identity operations".to_string(),
                due_date: date(2027, 9, 30),
                completed_on: None,
            }],
            resource_commitments: vec![ResourceCommitment {
                id: "RES-001".to_string(),
                resource: "one engineer for two sprints".to_string(),
                owner_role: "engineering manager".to_string(),
                due_date: date(2027, 8, 31),
                completed_on: Some(date(2027, 8, 31)),
            }],
            next_review_on: Some(date(2028, 1, 15)),
            private_retention_ref: "private://management-review/2027-01".to_string(),
        }
    }

    #[test]
    fn a_complete_review_is_valid() {
        assert!(valid_review().is_valid());
    }

    #[test]
    fn every_review_input_is_required() {
        let mut review = valid_review();
        review.inputs.trends = "  ".to_string();
        review.inputs.incidents = String::new();
        let defects = review.validate();
        assert!(defects.iter().any(|defect| defect.field == "inputs.trends"));
        assert!(defects
            .iter()
            .any(|defect| defect.field == "inputs.incidents"));
    }

    #[test]
    fn a_held_review_needs_a_next_review_and_private_retention() {
        let mut review = valid_review();
        review.next_review_on = None;
        review.private_retention_ref.clear();
        let defects = review.validate();
        assert!(defects
            .iter()
            .any(|defect| defect.field == "review.next_review_on"));
        assert!(defects
            .iter()
            .any(|defect| defect.field == "review.private_retention_ref"));
    }

    #[test]
    fn a_held_review_needs_a_decision() {
        let mut review = valid_review();
        review.decisions.clear();
        assert!(review
            .validate()
            .iter()
            .any(|defect| defect.field == "review.decisions"));
    }

    #[test]
    fn the_shared_summary_omits_decisions_commitments_and_retention() {
        let review = valid_review();
        let summary = review.shareable_summary();
        assert_eq!(summary.decisions_total, 1);
        assert_eq!(summary.decisions_complete, 0);
        assert_eq!(summary.commitments_total, 1);
        assert_eq!(summary.commitments_complete, 1);
        assert_eq!(summary.completion_percent, 50);
        let json = serde_json::to_string(&summary).unwrap_or_default();
        assert!(!json.contains("Fund identity workflow change"));
        assert!(!json.contains("one engineer for two sprints"));
        assert!(!json.contains("private://management-review"));
        assert!(!json.contains("2028-01-15"));
    }
}
