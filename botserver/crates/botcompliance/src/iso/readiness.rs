//! Aggregate ISO readiness over audits, reviews and corrective actions.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use super::audit::{AuditStatus, InternalAudit, ManagementReview, ReviewStatus};
use super::corrective::{CorrectiveAction, CorrectionStatus};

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
