use chrono::{Duration, NaiveDate, Utc};
use uuid::Uuid;

use super::audit::{
    AuditBlocker, AuditStatus, InternalAudit, ManagementReview, ReviewBlocker, ReviewInputs,
    ReviewStatus,
};
use super::corrective::{
    validate_issue_closure, ClosureBlocker, ClosureEvidence, CorrectionSource, CorrectionStatus,
    CorrectiveAction, IssueClosureBlocker,
};
use super::readiness::assess_readiness;

fn today() -> NaiveDate {
    Utc::now().date_naive()
}

fn finding(check_id: Uuid, status: CorrectionStatus, due: NaiveDate) -> CorrectiveAction {
    CorrectiveAction {
        id: Uuid::new_v4(),
        source: CorrectionSource::InternalAudit,
        source_check_id: Some(check_id),
        description: "finding".to_string(),
        root_cause: "root cause".to_string(),
        planned_action: "plan".to_string(),
        owner_id: Some(Uuid::new_v4()),
        due_date: Some(due),
        status,
        closure: None,
    }
}

fn audit() -> InternalAudit {
    InternalAudit::new(
        "Q1 internal audit".to_string(),
        "Access control".to_string(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        today() - Duration::days(1),
    )
}

fn review() -> ManagementReview {
    ManagementReview::new(today() - Duration::days(1), Some(Uuid::new_v4()))
}

fn complete_review() -> ManagementReview {
    let mut review = review();
    review
        .complete(
            Utc::now(),
            ReviewInputs {
                audit_results: true,
                corrective_action_status: true,
                risk_status: true,
                objectives: true,
                interested_parties: true,
            },
            vec!["accept the risk treatment plan".to_string()],
        )
        .expect("complete review");
    review
}

fn complete_audit() -> InternalAudit {
    let mut audit = audit();
    audit
        .complete(Utc::now(), "controls are effective")
        .expect("complete audit");
    audit
}

#[test]
fn an_auditor_cannot_audit_their_own_area() {
    let auditor = Uuid::new_v4();
    let mut audit = InternalAudit::new(
        "audit".to_string(),
        "scope".to_string(),
        auditor,
        auditor,
        today(),
    );
    let blockers = audit
        .complete(Utc::now(), "effective")
        .expect_err("independence must be enforced");
    assert!(blockers.contains(&AuditBlocker::AuditorNotIndependent));

    // Reassigning the auditor before completion repairs the record.
    audit.auditee_owner_id = Uuid::new_v4();
    assert!(audit.complete(Utc::now(), "effective").is_ok());
    assert_eq!(audit.status, AuditStatus::Completed);
    assert!(audit.is_well_formed());
}

#[test]
fn a_completed_audit_needs_a_conclusion() {
    let mut audit = audit();
    let blockers = audit
        .complete(Utc::now(), "   ")
        .expect_err("a blank conclusion must fail");
    assert!(blockers.contains(&AuditBlocker::MissingConclusion));
}

#[test]
fn a_management_review_needs_every_iso_input_and_a_decision() {
    let mut review = review();
    let blockers = review
        .complete(
            Utc::now(),
            ReviewInputs {
                audit_results: true,
                ..ReviewInputs::default()
            },
            Vec::new(),
        )
        .expect_err("incomplete review must fail");
    assert!(blockers
        .iter()
        .any(|blocker| matches!(blocker, ReviewBlocker::MissingInputs(missing) if missing.len() == 4)));
    assert!(blockers.contains(&ReviewBlocker::MissingDecisions));

    review
        .complete(
            Utc::now(),
            ReviewInputs {
                audit_results: true,
                corrective_action_status: true,
                risk_status: true,
                objectives: true,
                interested_parties: true,
            },
            vec!["decision".to_string()],
        )
        .expect("complete review");
    assert_eq!(review.status, ReviewStatus::Completed);
}

#[test]
fn a_review_without_a_chair_cannot_complete() {
    let mut review = ManagementReview::new(today(), None);
    let blockers = review
        .complete(Utc::now(), ReviewInputs::default(), vec!["x".to_string()])
        .expect_err("chair is required");
    assert!(blockers.contains(&ReviewBlocker::MissingChair));
}

#[test]
fn closing_an_issue_requires_notes_and_an_independent_verifier() {
    let assignee = Uuid::new_v4();
    let verifier = Uuid::new_v4();

    assert_eq!(
        validate_issue_closure(Some(assignee), Some(verifier), None, "resolved"),
        Err(vec![IssueClosureBlocker::MissingResolutionNotes])
    );
    assert_eq!(
        validate_issue_closure(Some(assignee), None, Some("done"), "closed"),
        Err(vec![IssueClosureBlocker::MissingVerifier])
    );
    assert_eq!(
        validate_issue_closure(Some(assignee), Some(assignee), Some("done"), "closed"),
        Err(vec![IssueClosureBlocker::SelfVerification])
    );
    assert!(validate_issue_closure(Some(assignee), Some(verifier), Some("done"), "closed").is_ok());
    assert!(validate_issue_closure(None, None, None, "in_progress").is_ok());
}

#[test]
fn a_corrective_action_needs_all_closure_evidence() {
    let owner = Uuid::new_v4();
    let action = CorrectiveAction {
        id: Uuid::new_v4(),
        source: CorrectionSource::InternalAudit,
        source_check_id: Some(Uuid::new_v4()),
        description: "finding".to_string(),
        root_cause: String::new(),
        planned_action: String::new(),
        owner_id: None,
        due_date: Some(today()),
        status: CorrectionStatus::Open,
        closure: None,
    };
    let blockers = action.closure_blockers();
    assert!(blockers.contains(&ClosureBlocker::WrongStatus));
    assert!(blockers.contains(&ClosureBlocker::MissingOwner));
    assert!(blockers.contains(&ClosureBlocker::MissingRootCause));
    assert!(blockers.contains(&ClosureBlocker::MissingPlannedAction));
    assert!(blockers.contains(&ClosureBlocker::MissingEvidence));

    let action = CorrectiveAction {
        owner_id: Some(owner),
        root_cause: "cause".to_string(),
        planned_action: "plan".to_string(),
        status: CorrectionStatus::PendingVerification,
        closure: Some(ClosureEvidence {
            verified_by: owner,
            verified_at: Utc::now(),
            evidence_reference: "evidence".to_string(),
            effectiveness_checked: false,
        }),
        ..action
    };
    let blockers = action.closure_blockers();
    assert!(blockers.contains(&ClosureBlocker::MissingEffectivenessCheck));
    assert!(blockers.contains(&ClosureBlocker::SelfVerification));

    let action = CorrectiveAction {
        closure: Some(ClosureEvidence {
            verified_by: Uuid::new_v4(),
            verified_at: Utc::now(),
            evidence_reference: "evidence".to_string(),
            effectiveness_checked: true,
        }),
        ..action
    };
    assert!(action.can_close());
}

#[test]
fn readiness_reports_missing_and_overdue_records() {
    let report = assess_readiness(&[], &[], &[], today());
    assert!(!report.ready);
    assert!(report
        .blockers
        .iter()
        .any(|blocker| blocker.contains("no internal audit")));
    assert!(report
        .blockers
        .iter()
        .any(|blocker| blocker.contains("no management review")));

    let overdue_audit = audit();
    let overdue_review = review();
    let overdue_action = finding(
        Uuid::new_v4(),
        CorrectionStatus::Open,
        today() - Duration::days(5),
    );
    let report = assess_readiness(
        &[overdue_audit],
        &[overdue_review],
        &[overdue_action],
        today(),
    );
    assert_eq!(report.audits_overdue, 1);
    assert_eq!(report.reviews_overdue, 1);
    assert_eq!(report.corrective_actions_overdue, 1);
    assert!(!report.ready);
}

#[test]
fn a_well_formed_audit_and_review_make_the_programme_ready() {
    let report = assess_readiness(&[complete_audit()], &[complete_review()], &[], today());
    assert!(report.ready, "unexpected blockers: {:?}", report.blockers);
    assert_eq!(report.audits_completed, 1);
    assert_eq!(report.reviews_completed, 1);
}

#[test]
fn an_open_finding_without_owner_or_due_date_is_a_blocker() {
    let mut action = finding(
        Uuid::new_v4(),
        CorrectionStatus::Open,
        today() + Duration::days(10),
    );
    action.owner_id = None;
    action.due_date = None;
    let report = assess_readiness(&[complete_audit()], &[complete_review()], &[action], today());
    assert!(!report.ready);
    assert!(report
        .blockers
        .iter()
        .any(|blocker| blocker.contains("no owner or due date")));
}
