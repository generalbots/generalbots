//! ISO management-system records that the compliance API previously lacked:
//! internal audits, management reviews, corrective-action closure, role
//! competence and role handover.
//!
//! The pure rules live in `audit` and `competence`; `db` maps the existing
//! `compliance_checks`, `compliance_issues`, `compliance_training_records` and
//! `rbac_*` rows onto them. Nothing here writes a new table, so the records
//! remain visible to the existing compliance report and audit trail.

pub mod audit;
pub mod competence;
pub mod db;
pub mod roles;

pub use audit::{
    assess_readiness, validate_issue_closure, AuditBlocker, AuditStatus, ClosureBlocker,
    ClosureEvidence, CorrectionSource, CorrectionStatus, CorrectiveAction, InternalAudit,
    IssueClosureBlocker, ManagementReview, ReadinessReport, ReviewBlocker, ReviewInputs,
    ReviewStatus,
};
pub use competence::{
    evaluate_competence, evaluate_handover, requirements_for_roles, CompetenceGap,
    CompetenceGapReason, CompetenceReport, HandoverBlocker, HandoverDecision, HandoverItem,
    HandoverItemKey, HandoverRequest, RoleTrainingRule, TrainingRequirement, HANDOVER_ITEMS,
    ROLE_TRAINING_RULES,
};
pub use roles::{normalize_role, RoleRegistry, PRIVILEGED_ROLES, SEEDED_ROLES};

/// `compliance_checks.check_type` for an internal audit record.
pub const AUDIT_CHECK_TYPE: &str = "iso_internal_audit";
/// `compliance_checks.check_type` for a management review record.
pub const REVIEW_CHECK_TYPE: &str = "iso_management_review";

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
