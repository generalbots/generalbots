//! Transactional core of a KYC decision.
//!
//! The HTTP handler owns the Diesel connection and runs this function inside
//! one transaction. The [`DecisionTx`] seam keeps every branch read, status
//! update, document update, decision-history insert, approval follow-up and
//! timeline entry on the same transaction connection, while tests can drive
//! the exact same decision flow with a deterministic in-memory store.

use axum::http::StatusCode;
use botbiometry::kyc::KycState;
use chrono::{DateTime, Utc};
use diesel::result::Error as DieselError;
use uuid::Uuid;

use crate::db;
use crate::lifecycle;
use crate::timeline;
use crate::verification::Verification;

#[derive(Debug)]
pub(crate) enum KycUpdateError {
    Http(StatusCode, String),
    Db(DieselError),
}

impl From<DieselError> for KycUpdateError {
    fn from(error: DieselError) -> Self {
        Self::Db(error)
    }
}

impl From<(StatusCode, String)> for KycUpdateError {
    fn from(error: (StatusCode, String)) -> Self {
        Self::Http(error.0, error.1)
    }
}

impl KycUpdateError {
    pub(crate) fn into_http(self) -> (StatusCode, String) {
        match self {
            Self::Http(status, message) => (status, message),
            Self::Db(error) => db::map_diesel_err(error),
        }
    }
}

pub(crate) fn http_error(status: StatusCode, message: impl Into<String>) -> KycUpdateError {
    KycUpdateError::Http(status, message.into())
}

/// The validated decision a reviewer is submitting.
pub(crate) struct DecisionRequest<'a> {
    pub state: KycState,
    pub documents: Option<&'a [String]>,
    pub reason: Option<&'a str>,
    pub actor: &'a str,
    pub fallback_reviewer: Option<&'a str>,
}

/// Result of committing or replaying a decision.
pub(crate) struct CommittedDecision {
    pub case: Verification,
    /// Present only for a fresh transition, so the caller audits committed
    /// work and never an idempotent replay or a rolled-back attempt.
    pub audit: Option<(String, DateTime<Utc>)>,
}

/// Storage operations that must all share one locked transaction.
pub(crate) trait DecisionTx {
    fn lock_status(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
    ) -> Result<Option<String>, KycUpdateError>;
    fn load_case(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
    ) -> Result<Option<Verification>, KycUpdateError>;
    fn update_status(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        status: &str,
        completed_at: Option<DateTime<Utc>>,
    ) -> Result<usize, KycUpdateError>;
    fn store_documents(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        documents: &[String],
    ) -> Result<usize, KycUpdateError>;
    fn reviewer(&mut self, branch: Uuid, actor: &str, fallback: Option<&str>) -> String;
    fn insert_decision(
        &mut self,
        branch: Uuid,
        case_id: Uuid,
        actor: &str,
        from_status: &str,
        to_status: &str,
        reason: Option<&str>,
        risk_score: Option<i32>,
    ) -> Result<(), KycUpdateError>;
    fn apply_decision(
        &mut self,
        branch: Uuid,
        profile_id: Uuid,
        documents: &[String],
        status: &str,
    ) -> Result<i32, KycUpdateError>;
    fn record_timeline(
        &mut self,
        branch: Uuid,
        contact_id: Uuid,
        subject: &str,
        description: &str,
    ) -> Result<(), KycUpdateError>;
}

fn not_found(case_id: Uuid) -> KycUpdateError {
    http_error(
        StatusCode::NOT_FOUND,
        format!("Verification {case_id} not found"),
    )
}

/// Locks the case, applies the lifecycle/evidence/reason rules and writes the
/// accepted status, document state, decision history, approval facts and
/// timeline together. Any error is propagated so the caller's transaction
/// rolls back every write before the retry.
pub(crate) fn commit_decision<S: DecisionTx>(
    store: &mut S,
    branch: Uuid,
    case_id: Uuid,
    req: DecisionRequest<'_>,
) -> Result<CommittedDecision, KycUpdateError> {
    let Some(current) = store.lock_status(branch, case_id)? else {
        return Err(not_found(case_id));
    };
    // An identical repeat of a terminal decision is a read of the already
    // recorded case: no second decision row, timeline entry or audit event.
    if crate::handlers::is_replay_terminal(req.state, &current) {
        let existing = store.load_case(branch, case_id)?.ok_or_else(|| not_found(case_id))?;
        return Ok(CommittedDecision {
            case: existing,
            audit: None,
        });
    }
    if let Err(error) = lifecycle::check_transition(&current, req.state) {
        return Err(http_error(
            StatusCode::CONFLICT,
            format!("KYC case {case_id} is {error}"),
        ));
    }
    // Snapshot the facts the reviewer is deciding on inside the lock: the
    // score stored in the decision trail is the one visible before the status
    // changes.
    let seen = store
        .load_case(branch, case_id)?
        .ok_or_else(|| not_found(case_id))?;
    let now = Utc::now();
    let completed_at = if req.state.is_terminal() {
        Some(now)
    } else {
        None
    };
    let updated = store.update_status(branch, case_id, req.state.as_status(), completed_at)?;
    if updated != 1 {
        return Err(http_error(
            StatusCode::CONFLICT,
            format!("KYC case {case_id} changed while it was being decided"),
        ));
    }
    if let Some(documents) = req.documents {
        let stored = store.store_documents(branch, case_id, documents)?;
        if stored != 1 {
            return Err(http_error(
                StatusCode::CONFLICT,
                format!("KYC case {case_id} changed while it was being decided"),
            ));
        }
    }
    // Bind the audit actor to the authenticated principal, not the body.
    let reviewer = store.reviewer(branch, req.actor, req.fallback_reviewer);
    store.insert_decision(
        branch,
        case_id,
        req.actor,
        &current,
        req.state.as_status(),
        req.reason,
        seen.risk_score,
    )?;
    // A terminal decision also persists the facts it decided on: the covered
    // documents become verified and the risk is recomputed from the new facts.
    if req.state.is_terminal() {
        let mut covered = seen.documents.clone();
        if let Some(documents) = req.documents {
            covered.extend(documents.iter().cloned());
        }
        store.apply_decision(
            branch,
            seen.user_id,
            &covered,
            req.state.as_status(),
        )?;
    }
    if let Some(contact_id) = seen.contact_id {
        let subject = timeline::subject(req.state);
        let description = timeline::description(
            req.state,
            seen.risk_score,
            req.reason,
            &reviewer,
        );
        store.record_timeline(branch, contact_id, subject, &description)?;
    }
    let result = store
        .load_case(branch, case_id)?
        .ok_or_else(|| not_found(case_id))?;
    Ok(CommittedDecision {
        case: result,
        audit: Some((current, now)),
    })
}

#[cfg(test)]
#[path = "commit_tests.rs"]
mod commit_tests;
