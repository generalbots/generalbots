//! Deterministic regression coverage for the #4424 acceptance criteria.
//!
//! The fake store models one branch-scoped case row with a `FOR UPDATE`-style
//! transaction snapshot: `transact` clones the committed state, runs the same
//! `commit_decision` used by the HTTP handler and replaces the committed state
//! only when the whole unit succeeds. Rejecting any store phase therefore
//! discards status, document, decision, approval and timeline writes exactly
//! as PostgreSQL does when the Diesel transaction rolls back.

use axum::http::StatusCode;
use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
struct FakeDecision {
    actor: String,
    from_status: String,
    to_status: String,
    reason: Option<String>,
    risk_score: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FailPhase {
    UpdateStatus,
    StoreDocuments,
    InsertDecision,
    ApplyDecision,
    RecordTimeline,
}

#[derive(Clone)]
struct FakeCase {
    branch: Uuid,
    case_id: Uuid,
    profile_id: Uuid,
    contact_id: Option<Uuid>,
    status: String,
    documents: Vec<String>,
    risk_score: Option<i32>,
    completed_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
    decisions: Vec<FakeDecision>,
    approvals: Vec<(Uuid, Vec<String>, String)>,
    timeline: Vec<String>,
    writes: usize,
    fail_on: Option<FailPhase>,
}

impl FakeCase {
    fn pending(branch: Uuid, case_id: Uuid, profile_id: Uuid, contact_id: Option<Uuid>) -> Self {
        Self {
            branch,
            case_id,
            profile_id,
            contact_id,
            status: "under_review".to_string(),
            documents: Vec::new(),
            risk_score: Some(42),
            completed_at: None,
            created_at: DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
                .expect("fixed timestamp")
                .with_timezone(&Utc),
            decisions: Vec::new(),
            approvals: Vec::new(),
            timeline: Vec::new(),
            writes: 0,
            fail_on: None,
        }
    }

    fn injected(&self, phase: FailPhase) -> Result<(), KycUpdateError> {
        if self.fail_on == Some(phase) {
            return Err(KycUpdateError::Db(diesel::result::Error::NotFound));
        }
        Ok(())
    }
}

impl DecisionTx for FakeCase {
    fn lock_status(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
    ) -> Result<Option<String>, KycUpdateError> {
        if branch != self.branch || case_id != self.case_id {
            return Ok(None);
        }
        Ok(Some(self.status.clone()))
    }

    fn load_case(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
    ) -> Result<Option<Verification>, KycUpdateError> {
        if branch != self.branch || case_id != self.case_id {
            return Ok(None);
        }
        let (reviewed_by_name, decision_reason) = match self.decisions.last() {
            Some(decision) => (Some(decision.actor.clone()), decision.reason.clone()),
            None => (None, None),
        };
        Ok(Some(Verification {
            id: self.case_id,
            user_id: self.profile_id,
            kind: "identity".to_string(),
            status: self.status.clone(),
            documents: self.documents.clone(),
            reviewed_by: None,
            created_at: self.created_at.clone(),
            completed_at: self.completed_at.clone(),
            contact_id: self.contact_id,
            risk_score: self.risk_score,
            risk_level: Some("low".to_string()),
            reasons: Vec::new(),
            reviewed_by_name,
            decided_at: None,
            decision_reason,
            legal_name: None,
            liveness_score: None,
            flagged: false,
            flag_reason: None,
            documents_detail: Vec::new(),
        }))
    }

    fn update_status(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        status: &str,
        completed_at: Option<DateTime<Utc>>,
    ) -> Result<usize, KycUpdateError> {
        if branch != self.branch || case_id != self.case_id {
            return Ok(0);
        }
        self.injected(FailPhase::UpdateStatus)?;
        self.writes += 1;
        self.status = status.to_string();
        if let Some(at) = completed_at {
            self.completed_at = Some(at);
        }
        Ok(1)
    }

    fn store_documents(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        documents: &[String],
    ) -> Result<usize, KycUpdateError> {
        if branch != self.branch || case_id != self.case_id {
            return Ok(0);
        }
        self.injected(FailPhase::StoreDocuments)?;
        self.writes += 1;
        self.documents = documents.to_vec();
        Ok(1)
    }

    fn reviewer(&mut self, branch: Uuid, actor: &str, fallback: Option<&str>) -> String {
        if branch != self.branch {
            return "system".to_string();
        }
        let trimmed = actor.trim();
        if !trimmed.is_empty() && trimmed != "system" {
            if let Some(label) = fallback.map(str::trim).filter(|label| !label.is_empty()) {
                return label.to_string();
            }
        }
        "system".to_string()
    }

    fn insert_decision(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        actor: &str,
        from_status: &str,
        to_status: &str,
        reason: Option<&str>,
        risk_score: Option<i32>,
    ) -> Result<(), KycUpdateError> {
        if branch != self.branch || case_id != self.case_id {
            return Err(http_error(
                StatusCode::NOT_FOUND,
                "wrong branch or case",
            ));
        }
        self.injected(FailPhase::InsertDecision)?;
        self.writes += 1;
        self.decisions.push(FakeDecision {
            actor: actor.to_string(),
            from_status: from_status.to_string(),
            to_status: to_status.to_string(),
            reason: reason.map(str::to_string),
            risk_score,
        });
        Ok(())
    }

    fn apply_decision(
        &mut self,
        branch: Uuid,
        profile_id: Uuid,
        documents: &[String],
        status: &str,
    ) -> Result<i32, KycUpdateError> {
        if branch != self.branch || profile_id != self.profile_id {
            return Err(http_error(
                StatusCode::NOT_FOUND,
                "wrong branch or profile",
            ));
        }
        self.injected(FailPhase::ApplyDecision)?;
        self.writes += 1;
        self.approvals
            .push((profile_id, documents.to_vec(), status.to_string()));
        Ok(17)
    }

    fn record_timeline(
        &mut self,
        branch: Uuid,
        contact_id: Uuid,
        subject: &str,
        description: &str,
    ) -> Result<(), KycUpdateError> {
        if branch != self.branch {
            return Err(http_error(
                StatusCode::NOT_FOUND,
                "wrong branch for timeline",
            ));
        }
        self.injected(FailPhase::RecordTimeline)?;
        self.writes += 1;
        self.timeline
            .push(format!("{contact_id}: {subject} - {description}"));
        Ok(())
    }
}

fn transact(
    db: &mut FakeCase,
    branch: Uuid,
    case_id: Uuid,
    req: DecisionRequest<'_>,
) -> Result<CommittedDecision, KycUpdateError> {
    // The snapshot plays the role of the open transaction: a failed statement
    // drops it and the committed row keeps the prior status, documents and
    // timeline.
    let mut working = db.clone();
    let result = commit_decision(&mut working, branch, case_id, req)?;
    *db = working;
    Ok(result)
}

#[test]
fn opposing_reviewers_leave_one_terminal_outcome_and_the_loser_reloads_it() {
    let branch = Uuid::new_v4();
    let case_id = Uuid::new_v4();
    let profile_id = Uuid::new_v4();
    let contact_id = Uuid::new_v4();
    let mut db = FakeCase::pending(branch, case_id, profile_id, Some(contact_id));
    let approved_documents = vec!["passport-synthetic-001".to_string()];
    let rejected_documents = vec!["passport-synthetic-001".to_string()];

    let winner = transact(
        &mut db,
        branch,
        case_id,
        DecisionRequest {
            state: KycState::Approved,
            documents: Some(approved_documents.as_slice()),
            reason: Some("documents checked"),
            actor: "reviewer-a",
            fallback_reviewer: Some("reviewer-a@example.test"),
        },
    )
    .expect("first reviewer commits");
    assert_eq!(winner.case.status, "approved");
    let completed_at = winner.case.completed_at.expect("completion timestamp");
    assert!(winner.audit.is_some(), "fresh transition is audited");
    assert_eq!(db.decisions.len(), 1);
    assert_eq!(db.decisions[0].actor, "reviewer-a");
    assert_eq!(db.decisions[0].to_status, "approved");
    assert_eq!(db.timeline.len(), 1);
    assert_eq!(db.approvals.len(), 1);
    assert_eq!(db.documents, approved_documents);

    // The second reviewer saw the pending case before the first commit and
    // now tries the opposing terminal decision under the same row lock.
    let loser = transact(
        &mut db,
        branch,
        case_id,
        DecisionRequest {
            state: KycState::Rejected,
            documents: Some(rejected_documents.as_slice()),
            reason: Some("suspected synthetic mismatch"),
            actor: "reviewer-b",
            fallback_reviewer: Some("reviewer-b@example.test"),
        },
    );
    assert!(matches!(
        loser,
        Err(KycUpdateError::Http(StatusCode::CONFLICT, message))
            if message.contains("terminal")
    ), "competing decision must report a terminal-state conflict");

    assert_eq!(db.status, "approved");
    assert_eq!(db.completed_at, Some(completed_at));
    assert_eq!(db.documents, approved_documents);
    assert_eq!(db.decisions.len(), 1);
    assert_eq!(db.decisions[0].actor, "reviewer-a");
    assert_eq!(db.timeline.len(), 1);
    assert_eq!(db.approvals.len(), 1);

    // The other view reloads the committed state instead of keeping its stale
    // pending card.
    let mut reader = db.clone();
    let refreshed = reader
        .load_case(branch, case_id)
        .expect("case load")
        .expect("case exists");
    assert_eq!(refreshed.status, "approved");
    assert_eq!(refreshed.completed_at, Some(completed_at));
    assert_eq!(refreshed.reviewed_by_name.as_deref(), Some("reviewer-a"));
    assert_eq!(
        refreshed.decision_reason.as_deref(),
        Some("documents checked")
    );
}

#[test]
fn persistence_failure_rolls_back_every_write_and_one_retry_transitions_once() {
    for phase in [
        FailPhase::UpdateStatus,
        FailPhase::StoreDocuments,
        FailPhase::InsertDecision,
        FailPhase::ApplyDecision,
        FailPhase::RecordTimeline,
    ] {
        let branch = Uuid::new_v4();
        let case_id = Uuid::new_v4();
        let profile_id = Uuid::new_v4();
        let contact_id = Uuid::new_v4();
        let mut db = FakeCase::pending(branch, case_id, profile_id, Some(contact_id));
        db.documents = vec!["national-id-synthetic-001".to_string()];
        db.risk_score = Some(35);
        let prior = db.clone();
        db.fail_on = Some(phase);
        let request_documents = vec!["passport-synthetic-002".to_string()];
        let request = || DecisionRequest {
            state: KycState::Approved,
            documents: Some(request_documents.as_slice()),
            reason: Some("verified against synthetic fixture"),
            actor: "reviewer-a",
            fallback_reviewer: Some("reviewer-a@example.test"),
        };

        let failed = transact(&mut db, branch, case_id, request());
        assert!(failed.is_err(), "phase {phase:?} must propagate failure");

        // The committed row is exactly what it was before the failed attempt.
        assert_eq!(db.status, prior.status, "{phase:?} changed status");
        assert_eq!(db.documents, prior.documents, "{phase:?} changed documents");
        assert_eq!(
            db.completed_at, prior.completed_at,
            "{phase:?} set completion time"
        );
        assert!(db.decisions.is_empty(), "{phase:?} kept a decision row");
        assert!(db.timeline.is_empty(), "{phase:?} kept a timeline entry");
        assert!(db.approvals.is_empty(), "{phase:?} kept document approval");
        assert_eq!(db.writes, prior.writes, "{phase:?} leaked a write");

        db.fail_on = None;
        let committed = transact(&mut db, branch, case_id, request())
            .expect("retry after rollback commits once");
        assert_eq!(committed.case.status, "approved");
        assert!(committed.case.completed_at.is_some());
        assert!(committed.audit.is_some());
        assert_eq!(db.decisions.len(), 1);
        assert_eq!(db.decisions[0].from_status, "under_review");
        assert_eq!(db.decisions[0].to_status, "approved");
        assert_eq!(db.decisions[0].risk_score, Some(35));
        assert_eq!(db.timeline.len(), 1);
        assert_eq!(db.approvals.len(), 1);
        let approval = &db.approvals[0];
        assert_eq!(approval.0, profile_id);
        assert_eq!(
            approval.1,
            vec![
                "national-id-synthetic-001".to_string(),
                "passport-synthetic-002".to_string(),
            ]
        );

        // A further identical retry is also a no-op.
        let writes = db.writes;
        let replay = transact(&mut db, branch, case_id, request())
            .expect("repeated accepted command succeeds as a read");
        assert!(replay.audit.is_none());
        assert_eq!(db.writes, writes);
        assert_eq!(db.decisions.len(), 1);
        assert_eq!(db.timeline.len(), 1);
    }
}

#[test]
fn repeated_accepted_command_keeps_completion_time_and_adds_no_history() {
    let branch = Uuid::new_v4();
    let case_id = Uuid::new_v4();
    let profile_id = Uuid::new_v4();
    let contact_id = Uuid::new_v4();
    let mut db = FakeCase::pending(branch, case_id, profile_id, Some(contact_id));
    let documents = vec!["passport-synthetic-003".to_string()];
    let request = || DecisionRequest {
        state: KycState::Approved,
        documents: Some(documents.as_slice()),
        reason: Some("accepted synthetic case"),
        actor: "reviewer-a",
        fallback_reviewer: Some("reviewer-a@example.test"),
    };

    let first = transact(&mut db, branch, case_id, request()).expect("initial decision");
    let completed_at = first.case.completed_at.expect("completion time");
    assert!(first.audit.is_some());
    let decisions = db.decisions.clone();
    let timeline = db.timeline.clone();
    let approvals = db.approvals.clone();
    let writes = db.writes;

    let repeated = transact(&mut db, branch, case_id, request()).expect("repeated decision");
    assert!(
        repeated.audit.is_none(),
        "repeat must not emit a second event"
    );
    assert_eq!(repeated.case.status, "approved");
    assert_eq!(repeated.case.completed_at, Some(completed_at));
    assert_eq!(db.status, "approved");
    assert_eq!(db.completed_at, Some(completed_at));
    assert_eq!(db.decisions, decisions, "no second history entry");
    assert_eq!(db.timeline, timeline, "no second timeline entry");
    assert_eq!(db.approvals, approvals, "no second approval write");
    assert_eq!(db.writes, writes, "repeat performs no database write");
}
