//! ISO/IEC 27001 internal audit, management review and corrective-action closure.
//!
//! The source review found that repository activity alone cannot show whether
//! control effectiveness is evaluated, findings are escalated, resources are
//! assigned and corrections are tested. This module turns those expectations
//! into data contracts and state transitions that can be checked offline:
//!
//! * [`audit_program`] records the risk-based scope, criteria, sampling rules,
//!   dates and reviewer independence, and proves that evidence spans more than
//!   one edition and operating period.
//! * [`findings`] keeps an observation separate from a confirmed
//!   nonconformity. A nonconformity carries its requirement, evidence,
//!   correction, cause analysis, corrective action, owner role, target date and
//!   effectiveness test. An ineffective test reopens it; issue closure alone
//!   never closes it.
//! * [`management_review`] requires every review input, keeps decisions,
//!   resource commitments and the next review private, and exposes only an
//!   aggregate completion summary.
//!
//! The module is database-free on purpose, like the sibling assurance module:
//! an HTTP or import layer maps stored rows into these values, then calls the
//! validators below. No customer names, evidence contents or audit artifacts are
//! part of the shareable summary types.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

pub mod audit_program;
pub mod findings;
pub mod management_review;

pub use audit_program::{
    AuditPlan, AuditProgram, AuditRiskLink, AuditSample, AuditStatus, EvidenceSample,
    ReviewerIndependence,
};
pub use findings::{
    AuditFinding, CorrectiveAction, CorrectiveActionStatus, EffectivenessOutcome,
    EffectivenessTest, FindingKind, FindingState, FindingTransition, Nonconformity,
};
pub use management_review::{
    ManagementReview, ManagementReviewSummary, ResourceCommitment, ReviewDecision, ReviewInputs,
};

/// One validation finding with a stable machine field and an auditor message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InternalAuditDefect {
    pub subject_id: String,
    pub field: String,
    pub message: String,
}

impl InternalAuditDefect {
    pub fn new(subject_id: &str, field: &str, message: &str) -> Self {
        Self {
            subject_id: subject_id.to_string(),
            field: field.to_string(),
            message: message.to_string(),
        }
    }
}

pub(crate) fn has_text(value: &str) -> bool {
    !value.trim().is_empty()
}

/// Aggregate, non-sensitive completion status safe to share outside the audit
/// team. It contains counts only: no finding text, owner names, evidence
/// references, decision text or review dates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditProgramStatus {
    pub audits_planned: usize,
    pub audits_completed: usize,
    pub observations: usize,
    pub nonconformities: usize,
    pub nonconformities_open: usize,
    pub nonconformities_overdue: usize,
    pub corrective_actions_open: usize,
    pub corrective_actions_verified: usize,
    pub corrective_actions_reopened: usize,
    pub reviews_held: usize,
    pub reviews_due: usize,
    pub decisions_open: usize,
    pub commitments_open: usize,
    pub commitments_overdue: usize,
}

/// Build the aggregate status used for the shared completion view.
pub fn program_status(
    program: &AuditProgram,
    findings: &[AuditFinding],
    reviews: &[ManagementReview],
    as_of: NaiveDate,
) -> AuditProgramStatus {
    let observations = findings
        .iter()
        .filter(|finding| finding.kind == FindingKind::Observation)
        .count();
    let nonconformities = findings
        .iter()
        .filter(|finding| finding.kind == FindingKind::Nonconformity)
        .count();

    let mut nonconformities_open = 0usize;
    let mut nonconformities_overdue = 0usize;
    let mut corrective_actions_open = 0usize;
    let mut corrective_actions_verified = 0usize;
    let mut corrective_actions_reopened = 0usize;

    for finding in findings {
        corrective_actions_reopened += finding.reopened_count as usize;
        if let Some(nonconformity) = &finding.nonconformity {
            if nonconformity.corrective_action.status == CorrectiveActionStatus::VerifiedEffective {
                corrective_actions_verified += 1;
            } else {
                corrective_actions_open += 1;
            }
        }
        if finding.kind == FindingKind::Observation || finding.state == FindingState::Closed {
            continue;
        }
        nonconformities_open += 1;
        if let Some(nonconformity) = &finding.nonconformity {
            if nonconformity.corrective_action.target_date < as_of {
                nonconformities_overdue += 1;
            }
        }
    }

    let mut reviews_held = 0usize;
    let mut reviews_due = 0usize;
    let mut decisions_open = 0usize;
    let mut commitments_open = 0usize;
    let mut commitments_overdue = 0usize;

    for review in reviews {
        if review.held_on.is_some() {
            reviews_held += 1;
        } else if review.scheduled_on <= as_of {
            reviews_due += 1;
        }
        decisions_open += review
            .decisions
            .iter()
            .filter(|decision| decision.completed_on.is_none())
            .count();
        for commitment in &review.resource_commitments {
            if commitment.completed_on.is_none() {
                commitments_open += 1;
                if commitment.due_date < as_of {
                    commitments_overdue += 1;
                }
            }
        }
    }

    AuditProgramStatus {
        audits_planned: program.audits.len(),
        audits_completed: program
            .audits
            .iter()
            .filter(|audit| audit.status == AuditStatus::Completed)
            .count(),
        observations,
        nonconformities,
        nonconformities_open,
        nonconformities_overdue,
        corrective_actions_open,
        corrective_actions_verified,
        corrective_actions_reopened,
        reviews_held,
        reviews_due,
        decisions_open,
        commitments_open,
        commitments_overdue,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(year: i32, month: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, month, day).unwrap_or_default()
    }

    fn sample(edition: &str, start: NaiveDate, end: NaiveDate) -> EvidenceSample {
        EvidenceSample {
            reference: format!("EVID-{edition}-{}", start.format("%Y%m")),
            edition: edition.to_string(),
            period_start: start,
            period_end: end,
        }
    }

    fn independence() -> ReviewerIndependence {
        ReviewerIndependence {
            auditor_roles: vec!["auditor".to_string()],
            audited_roles: vec!["operations".to_string()],
            independence_confirmed: true,
            conflict_declaration_ref: None,
        }
    }

    fn program() -> AuditProgram {
        let audit_plan = AuditPlan {
            id: "AUD-2027-01".to_string(),
            scope: "Cloud and desktop editions".to_string(),
            criteria: vec!["ISO/IEC 27001:2022".to_string()],
            sample: AuditSample {
                population: "change, access and incident records".to_string(),
                method: "risk-based sample".to_string(),
                sample_size: 25,
                evidence: vec![
                    sample("cloud", date(2027, 1, 1), date(2027, 3, 31)),
                    sample("desktop", date(2027, 4, 1), date(2027, 6, 30)),
                ],
            },
            planned_start: date(2027, 7, 1),
            planned_end: date(2027, 7, 31),
            lead_auditor_role: "internal audit lead".to_string(),
            independence: independence(),
            status: AuditStatus::Completed,
        };
        AuditProgram {
            id: "PROG-2027".to_string(),
            organization: "Example Org".to_string(),
            edition_boundary: "cloud and desktop".to_string(),
            scope: "information security management system".to_string(),
            period_start: date(2027, 1, 1),
            period_end: date(2027, 12, 31),
            criteria: vec!["ISO/IEC 27001:2022".to_string()],
            risk_links: vec![AuditRiskLink {
                risk_id: "R-001".to_string(),
                rationale: "access control risk".to_string(),
            }],
            audits: vec![audit_plan],
            minimum_editions: 2,
            minimum_periods: 2,
        }
    }

    fn observation() -> AuditFinding {
        AuditFinding {
            id: "OBS-001".to_string(),
            audit_id: "AUD-2027-01".to_string(),
            evidence_ref: "EVID-001".to_string(),
            requirement: "A.5.15 access control".to_string(),
            kind: FindingKind::Observation,
            description: "Sample missed one joiner ticket; no control failure observed".to_string(),
            correction: None,
            nonconformity: None,
            state: FindingState::Open,
            issue_closed: true,
            reopened_count: 0,
            opened_on: date(2027, 7, 5),
            closed_on: None,
        }
    }

    fn nonconformity() -> AuditFinding {
        AuditFinding {
            id: "NC-001".to_string(),
            audit_id: "AUD-2027-01".to_string(),
            evidence_ref: "EVID-002".to_string(),
            requirement: "A.5.15 access control".to_string(),
            kind: FindingKind::Nonconformity,
            description: "Leaver retained access for nine days".to_string(),
            correction: Some("Access removed and sessions revoked".to_string()),
            nonconformity: Some(Nonconformity {
                cause_analysis: "Offboarding checklist bypassed for one tenant".to_string(),
                corrective_action: CorrectiveAction {
                    action: "Enforce checklist gate in the identity workflow".to_string(),
                    owner_role: "identity operations".to_string(),
                    target_date: date(2027, 8, 31),
                    status: CorrectiveActionStatus::Implemented,
                    effectiveness_test: None,
                },
            }),
            state: FindingState::VerificationPending,
            issue_closed: true,
            reopened_count: 0,
            opened_on: date(2027, 7, 5),
            closed_on: None,
        }
    }

    fn review() -> ManagementReview {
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
                completed_on: None,
            }],
            next_review_on: Some(date(2028, 1, 15)),
            private_retention_ref: "private://management-review/2027-01".to_string(),
        }
    }

    #[test]
    fn a_complete_cycle_validates_and_reports_only_aggregates() {
        let program = program();
        assert!(program.validate().is_empty());

        let mut observation = observation();
        assert!(observation.close_observation(date(2027, 7, 6)).is_ok());

        let mut finding = nonconformity();
        let ineffective = EffectivenessTest {
            method: "sample re-test".to_string(),
            evidence_ref: "EVID-010".to_string(),
            verified_on: date(2027, 9, 5),
            verified_by_role: "internal audit".to_string(),
            outcome: EffectivenessOutcome::Ineffective,
        };
        assert!(finding.verify_effectiveness(ineffective).is_ok());
        assert_eq!(finding.state, FindingState::Open);
        assert_eq!(finding.reopened_count, 1);

        let effective = EffectivenessTest {
            method: "sample re-test".to_string(),
            evidence_ref: "EVID-011".to_string(),
            verified_on: date(2027, 10, 5),
            verified_by_role: "internal audit".to_string(),
            outcome: EffectivenessOutcome::Effective,
        };
        assert!(finding.verify_effectiveness(effective).is_ok());
        assert_eq!(finding.state, FindingState::Closed);
        assert_eq!(
            finding
                .nonconformity
                .as_ref()
                .map(|value| value.corrective_action.status),
            Some(CorrectiveActionStatus::VerifiedEffective)
        );

        let review = review();
        assert!(review.validate().is_empty());
        let summary = review.shareable_summary();
        let json = serde_json::to_string(&summary).unwrap_or_default();
        assert!(!json.contains("Fund identity workflow change"));
        assert!(!json.contains("private://management-review"));
        assert_eq!(summary.decisions_total, 1);
        assert_eq!(summary.decisions_complete, 0);

        let status = program_status(
            &program,
            &[observation, finding],
            &[review],
            date(2027, 10, 31),
        );
        assert_eq!(status.audits_planned, 1);
        assert_eq!(status.audits_completed, 1);
        assert_eq!(status.observations, 1);
        assert_eq!(status.nonconformities, 1);
        assert_eq!(status.nonconformities_open, 0);
        assert_eq!(status.corrective_actions_verified, 1);
        assert_eq!(status.corrective_actions_reopened, 1);
        assert_eq!(status.reviews_held, 1);
        assert_eq!(status.decisions_open, 1);
        assert_eq!(status.commitments_open, 1);
    }
}
