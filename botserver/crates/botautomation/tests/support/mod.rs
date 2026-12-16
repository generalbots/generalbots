//! #3573 — in-memory fixture for the approval-bound delayed-work queue.
//!
//! The shipped [`delayed_work_is_authorized`] decision answers "is this row
//! still in the caller's scope". A delayed job needs two more facts before it
//! may act: the approval that was reviewed must still cover the exact action,
//! immutable input revision and destination, and the permission/approval must
//! still be live at execution time *and* immediately before the side effect.
//!
//! [`FakeQueue`] is a durable stand-in for the queue rows: it persists the
//! bound job, deduplicates by job + revision and appends one audit event per
//! transition. A refusal never reaches `writes`. No database is used.

use botautomation::delayed_authorization::{delayed_work_is_authorized, DelayedWorkScope, Refusal};
use std::collections::HashMap;
use uuid::Uuid;

pub const OWNER: Uuid = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
pub const ORG: Uuid = Uuid::from_u128(0x2222_2222_2222_2222_2222_2222_2222_2222);
pub const OTHER_ORG: Uuid = Uuid::from_u128(0x3333_3333_3333_3333_3333_3333_3333_3333);
pub const BRANCH: Uuid = Uuid::from_u128(0x4444_4444_4444_4444_4444_4444_4444_4444);
pub const OTHER_BRANCH: Uuid = Uuid::from_u128(0x5555_5555_5555_5555_5555_5555_5555_5555);

pub fn job_id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

pub fn scope() -> DelayedWorkScope {
    DelayedWorkScope::new(OWNER, Some(ORG), Some(BRANCH))
}

/// The immutable facts a reviewer approved. Any difference is a new review.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobBinding {
    pub action: String,
    pub input_revision: String,
    pub destination: String,
}

impl JobBinding {
    pub fn approved(action: &str, input_revision: &str, destination: &str) -> Self {
        Self {
            action: action.to_string(),
            input_revision: input_revision.to_string(),
            destination: destination.to_string(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalState {
    Approved,
    /// Legacy or partially migrated row: no reviewed binding is recorded.
    Missing,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DelayedJob {
    pub id: Uuid,
    pub binding: JobBinding,
    pub scope: DelayedWorkScope,
    pub approval: ApprovalState,
    pub enabled: bool,
}

impl DelayedJob {
    pub fn approved(id: Uuid) -> Self {
        Self {
            id,
            binding: JobBinding::approved("send-report", "rev-7", "email:owner@example.org"),
            scope: scope(),
            approval: ApprovalState::Approved,
            enabled: true,
        }
    }

    /// A row created before the approval fields existed: the empty binding and
    /// `Missing` state force a fresh review instead of a silent run.
    pub fn legacy(id: Uuid) -> Self {
        Self {
            id,
            binding: JobBinding::approved("", "", ""),
            scope: scope(),
            approval: ApprovalState::Missing,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JobState {
    Queued,
    Running,
    Blocked,
    ReapprovalNeeded,
    Canceled,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    Queued,
    Claimed,
    Authorized,
    Blocked,
    ReapprovalNeeded,
    Canceled,
    Completed,
    DuplicateSuppressed,
}

impl Transition {
    pub fn code(self) -> &'static str {
        match self {
            Self::Queued => "job-queued",
            Self::Claimed => "job-claimed",
            Self::Authorized => "job-authorized",
            Self::Blocked => "job-blocked",
            Self::ReapprovalNeeded => "job-reapproval-needed",
            Self::Canceled => "job-canceled",
            Self::Completed => "job-completed",
            Self::DuplicateSuppressed => "job-duplicate-suppressed",
        }
    }
}

/// Minimal audit row: a stable token, no ids or payload data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEvent {
    pub job_id: Uuid,
    pub transition: Transition,
    pub reason: &'static str,
}

impl AuditEvent {
    pub fn new(job_id: Uuid, transition: Transition, reason: &'static str) -> Self {
        Self {
            job_id,
            transition,
            reason,
        }
    }

    pub fn code(&self) -> &'static str {
        self.transition.code()
    }
}

/// What a worker sees when it claims the job and immediately before it writes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Execution {
    pub bot_scope: Option<(Uuid, Uuid)>,
    pub binding: JobBinding,
    pub permission_revoked: bool,
}

pub fn execution() -> Execution {
    Execution {
        bot_scope: Some((ORG, BRANCH)),
        binding: JobBinding::approved("send-report", "rev-7", "email:owner@example.org"),
        permission_revoked: false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Run,
    ScopeRefused(Refusal),
    PermissionRevoked,
    ReapprovalNeeded,
    ApprovalCanceled,
}

impl Decision {
    pub fn code(self) -> &'static str {
        match self {
            Self::Run => "job-run",
            Self::ScopeRefused(refusal) => refusal.code(),
            Self::PermissionRevoked => "job-permission-revoked",
            Self::ReapprovalNeeded => "job-reapproval-needed",
            Self::ApprovalCanceled => "job-approval-canceled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedResult {
    pub job_id: Uuid,
    pub binding: JobBinding,
    pub result_id: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Committed(CommittedResult),
    Duplicate(CommittedResult),
    Refused(Decision),
    Unknown,
}

#[derive(Debug, Default)]
pub struct FakeQueue {
    /// Durable job rows; this replaces the queue table in the test.
    pub jobs: HashMap<Uuid, DelayedJob>,
    state: HashMap<Uuid, JobState>,
    /// Committed results keyed by `job id + immutable input revision`.
    pub results: HashMap<String, CommittedResult>,
    /// Consequential effects, one entry per committed result.
    pub writes: Vec<CommittedResult>,
    /// Deliveries, also one per committed result; a blocked job has none.
    pub deliveries: Vec<Uuid>,
    pub audit: Vec<AuditEvent>,
}

impl FakeQueue {
    pub fn submit(&mut self, job: DelayedJob) {
        let id = job.id;
        self.state.insert(id, JobState::Queued);
        self.jobs.insert(id, job);
        self.record(id, Transition::Queued, "job-submitted");
    }

    pub fn persisted(&self, id: Uuid) -> Option<&DelayedJob> {
        self.jobs.get(&id)
    }

    pub fn state_of(&self, id: Uuid) -> Option<JobState> {
        self.state.get(&id).copied()
    }

    pub fn audit_for(&self, id: Uuid) -> Vec<&AuditEvent> {
        self.audit
            .iter()
            .filter(|event| event.job_id == id)
            .collect()
    }

    fn record(&mut self, id: Uuid, transition: Transition, reason: &'static str) {
        self.audit.push(AuditEvent::new(id, transition, reason));
    }

    fn transition(
        &mut self,
        id: Uuid,
        state: JobState,
        transition: Transition,
        reason: &'static str,
    ) {
        let previous = self.state.insert(id, state);
        if previous != Some(state) {
            self.record(id, transition, reason);
        }
    }

    /// The same decision the worker applies at claim time and before the write.
    fn authorize(job: &DelayedJob, at: &Execution) -> Decision {
        if let Err(refusal) = delayed_work_is_authorized(job.enabled, job.scope, at.bot_scope) {
            return Decision::ScopeRefused(refusal);
        }
        match job.approval {
            ApprovalState::Approved => {}
            ApprovalState::Missing => return Decision::ReapprovalNeeded,
            ApprovalState::Canceled => return Decision::ApprovalCanceled,
        }
        if at.permission_revoked {
            return Decision::PermissionRevoked;
        }
        if at.binding != job.binding {
            return Decision::ReapprovalNeeded;
        }
        Decision::Run
    }

    fn finish(&mut self, id: Uuid, decision: Decision) {
        let (state, transition) = match decision {
            Decision::Run => return,
            Decision::ScopeRefused(_) | Decision::PermissionRevoked => {
                (JobState::Blocked, Transition::Blocked)
            }
            Decision::ReapprovalNeeded => {
                (JobState::ReapprovalNeeded, Transition::ReapprovalNeeded)
            }
            Decision::ApprovalCanceled => (JobState::Canceled, Transition::Canceled),
        };
        self.transition(id, state, transition, decision.code());
    }

    pub fn execute(&mut self, id: Uuid, claim: &Execution, before_effect: &Execution) -> Outcome {
        let Some(job) = self.jobs.get(&id).cloned() else {
            return Outcome::Unknown;
        };
        if self.state_of(id) == Some(JobState::Completed) {
            if let Some(existing) = self.result_for(&job) {
                self.record(id, Transition::DuplicateSuppressed, "job-already-completed");
                return Outcome::Duplicate(existing);
            }
        }

        self.transition(id, JobState::Running, Transition::Claimed, "job-claimed");
        let at_claim = Self::authorize(&job, claim);
        if at_claim != Decision::Run {
            self.finish(id, at_claim);
            return Outcome::Refused(at_claim);
        }
        self.record(id, Transition::Authorized, at_claim.code());

        // Re-check after claiming and immediately before the consequential
        // write: a revocation between the two steps still produces no effect.
        let before_write = Self::authorize(&job, before_effect);
        if before_write != Decision::Run {
            self.finish(id, before_write);
            return Outcome::Refused(before_write);
        }

        let key = idempotency_key(&job);
        if let Some(existing) = self.results.get(&key).cloned() {
            self.record(
                id,
                Transition::DuplicateSuppressed,
                "job-duplicate-suppressed",
            );
            self.state.insert(id, JobState::Completed);
            return Outcome::Duplicate(existing);
        }

        let result = CommittedResult {
            job_id: id,
            binding: job.binding.clone(),
            result_id: Uuid::new_v4(),
        };
        self.results.insert(key, result.clone());
        self.writes.push(result.clone());
        self.deliveries.push(id);
        self.transition(
            id,
            JobState::Completed,
            Transition::Completed,
            "job-completed",
        );
        Outcome::Committed(result)
    }

    fn result_for(&self, job: &DelayedJob) -> Option<CommittedResult> {
        self.results.get(&idempotency_key(job)).cloned()
    }
}

fn idempotency_key(job: &DelayedJob) -> String {
    format!("{}:{}", job.id, job.binding.input_revision)
}
