//! Pure builders for deterministic approval fixture records.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use super::super::engine;
use super::super::signing::{sign_decision, version_hash};
use super::super::types::{
    ApprovalRecord, ApprovalStatus, ApprovalStep, DecisionKind, SignedDecision, StepKind, StepMode,
};
use super::fixture_id;

/// Actor ids used by the fixture route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureActors {
    pub owner: String,
    pub draft_owner: String,
    pub reviewer_a: String,
    pub reviewer_b: String,
    pub approver: String,
    pub signer: String,
}

/// Immutable identity fields for one synthetic fixture record.
pub(super) struct RecordSpec<'a> {
    pub key: &'a str,
    pub doc_id: &'a str,
    pub doc_class: &'a str,
    pub title: &'a str,
}

/// One synthetic signed decision to append to a fixture record.
pub(super) struct DecisionSpec<'a> {
    pub step_id: &'a str,
    pub actor: &'a str,
    pub kind: DecisionKind,
    pub reason: &'a str,
    pub comment: &'a str,
    pub at: DateTime<Utc>,
}

pub(super) fn utc(seconds: i64) -> DateTime<Utc> {
    DateTime::<Utc>::from_timestamp(seconds, 0).unwrap_or_default()
}

fn step(
    id: &str,
    title: &str,
    mode: StepMode,
    kind: StepKind,
    approvers: &[&str],
    sla_secs: i64,
    escalate_to: Option<&str>,
) -> ApprovalStep {
    ApprovalStep {
        id: id.to_string(),
        title: title.to_string(),
        mode,
        kind,
        approvers: approvers.iter().map(|name| (*name).to_string()).collect(),
        groups: Vec::new(),
        sla_secs,
        escalate_to: escalate_to.map(str::to_string),
        quorum: 0,
    }
}

pub(super) fn standard_route(actors: &FixtureActors) -> Vec<ApprovalStep> {
    vec![
        step(
            "reviewers",
            "Parallel reviewers",
            StepMode::Parallel,
            StepKind::Review,
            &[&actors.reviewer_a, &actors.reviewer_b],
            86_400,
            Some(&actors.approver),
        ),
        step(
            "approver",
            "Authorized approver",
            StepMode::Sequential,
            StepKind::Approval,
            &[&actors.approver],
            0,
            None,
        ),
        step(
            "esign",
            "Electronic signature",
            StepMode::Sequential,
            StepKind::Signature,
            &[&actors.signer],
            0,
            None,
        ),
    ]
}

pub(super) fn base_record(
    tenant: &str,
    branch: Uuid,
    spec: RecordSpec<'_>,
    owner: &str,
    content: &str,
    created_at: DateTime<Utc>,
) -> ApprovalRecord {
    ApprovalRecord {
        id: fixture_id(branch, spec.key),
        tenant: tenant.to_string(),
        doc_id: spec.doc_id.to_string(),
        doc_class: spec.doc_class.to_string(),
        title: spec.title.to_string(),
        owner: owner.to_string(),
        version_hash: version_hash(content.as_bytes()),
        route: Vec::new(),
        status: ApprovalStatus::Draft,
        current_step: 0,
        step_progress: 0,
        message: String::new(),
        due_at: None,
        step_started_at: created_at,
        delegations: Vec::new(),
        decisions: Vec::new(),
        reminder_sent: false,
        escalation_sent: false,
        published: None,
        created_at,
        updated_at: created_at,
    }
}

pub(super) fn append_decision(
    record: &mut ApprovalRecord,
    secret: &[u8],
    branch: Uuid,
    spec: DecisionSpec<'_>,
) -> SignedDecision {
    let prev_hash = record
        .decisions
        .last()
        .map(|decision| decision.signature.clone())
        .unwrap_or_else(|| record.version_hash.clone());
    let body = engine::decision_body(
        record.id,
        spec.step_id,
        spec.actor,
        spec.kind,
        spec.reason,
        spec.comment,
        &record.version_hash,
        &prev_hash,
        spec.at.timestamp(),
    );
    let index = record.decisions.len();
    let decision = SignedDecision {
        id: fixture_id(branch, &format!("decision:{}:{index}", record.id)),
        step_id: spec.step_id.to_string(),
        actor: spec.actor.to_string(),
        decision: spec.kind,
        reason: spec.reason.to_string(),
        comment: spec.comment.to_string(),
        version_hash: record.version_hash.clone(),
        prev_hash,
        signature: sign_decision(secret, spec.at.timestamp(), &body),
        decided_at: spec.at,
    };
    record.decisions.push(decision.clone());
    decision
}
