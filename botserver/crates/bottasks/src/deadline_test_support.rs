//! Deterministic offline fixture for #4305 reminder delivery. It provides a
//! fake clock, an in-memory notification sink with fault injection and a
//! durable job queue that mirrors the SQL claim/unique-key contract, so the
//! worker scenarios run without a database or real recipients.

use std::collections::HashSet;

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::deadline::{plan_reminder_jobs, ReminderPolicy};
use crate::deadline_store::ReminderJobRow;
use crate::task_api::deadline_rules::{
    is_paused_status, is_terminal_status, needs_owner_followup,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FakeClock {
    now: DateTime<Utc>,
}

impl FakeClock {
    pub(crate) fn at(now: DateTime<Utc>) -> Self {
        Self { now }
    }

    pub(crate) fn now(&self) -> DateTime<Utc> {
        self.now
    }

    pub(crate) fn advance(&mut self, delta: Duration) {
        self.now += delta;
    }
}

#[derive(Debug, Clone)]
pub(crate) struct HumanTask {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub status: String,
    pub assignee_id: Option<Uuid>,
    pub due_date: Option<DateTime<Utc>>,
    pub due_revision: i32,
    pub response_at: Option<DateTime<Utc>>,
    pub blocked_by_dependency: bool,
}

impl HumanTask {
    pub(crate) fn new(branch_id: Uuid, owner: Option<Uuid>, due: DateTime<Utc>) -> Self {
        Self {
            id: Uuid::new_v4(),
            branch_id,
            status: "open".to_string(),
            assignee_id: owner,
            due_date: Some(due),
            due_revision: 1,
            response_at: None,
            blocked_by_dependency: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VisibleNotification {
    pub recipient: Uuid,
    pub kind: &'static str,
    pub resource_type: &'static str,
    pub resource_id: String,
    pub stage: String,
    pub title: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordedEvent {
    pub kind: String,
    pub stage: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct FakeWorld {
    pub clock: FakeClock,
    pub tasks: Vec<HumanTask>,
    pub policies: Vec<ReminderPolicy>,
    pub jobs: Vec<ReminderJobRow>,
    pub notifications: Vec<VisibleNotification>,
    pub events: Vec<RecordedEvent>,
    pub transient_failures_left: usize,
    pub invalid_destinations: HashSet<Uuid>,
    pub permanent_refusals: HashSet<Uuid>,
    pub opt_out_recipients: HashSet<Uuid>,
    pub crash_after_provider_acceptance: bool,
}

impl FakeWorld {
    pub(crate) fn new(now: DateTime<Utc>) -> Self {
        Self {
            clock: FakeClock::at(now),
            tasks: Vec::new(),
            policies: Vec::new(),
            jobs: Vec::new(),
            notifications: Vec::new(),
            events: Vec::new(),
            transient_failures_left: 0,
            invalid_destinations: HashSet::new(),
            permanent_refusals: HashSet::new(),
            opt_out_recipients: HashSet::new(),
            crash_after_provider_acceptance: false,
        }
    }

    pub(crate) fn add_task(&mut self, task: HumanTask) -> Uuid {
        let id = task.id;
        self.tasks.push(task);
        id
    }

    pub(crate) fn add_policy(&mut self, mut policy: ReminderPolicy, task_id: Uuid) -> Uuid {
        policy.task_id = Some(task_id);
        let id = policy.id;
        self.policies.push(policy);
        id
    }

    pub(crate) fn task_mut(&mut self, task_id: Uuid) -> &mut HumanTask {
        let Some(task) = self.tasks.iter_mut().find(|task| task.id == task_id) else {
            unreachable!("fixture task must exist");
        };
        task
    }

    pub(crate) fn policy_mut(&mut self, task_id: Uuid) -> &mut ReminderPolicy {
        let Some(policy) = self
            .policies
            .iter_mut()
            .find(|policy| policy.task_id == Some(task_id))
        else {
            unreachable!("fixture policy must exist");
        };
        policy
    }

    pub(crate) fn job(&self, task_id: Uuid, stage: &str) -> Option<&ReminderJobRow> {
        self.jobs
            .iter()
            .find(|job| job.task_id == task_id && job.stage == stage)
    }

    pub(crate) fn events_of(&self, kind: &str) -> Vec<&RecordedEvent> {
        self.events
            .iter()
            .filter(|event| event.kind == kind)
            .collect()
    }

    pub(crate) fn pending_jobs(&self) -> usize {
        self.jobs
            .iter()
            .filter(|job| matches!(job.status.as_str(), "queued" | "claimed" | "provider_accepted"))
            .count()
    }

    pub(crate) fn record_event(&mut self, kind: &str, stage: Option<&str>, reason: Option<&str>) {
        self.events.push(RecordedEvent {
            kind: kind.to_string(),
            stage: stage.map(str::to_string),
            reason: reason.map(str::to_string),
        });
    }

    pub(crate) fn update_job(
        &mut self,
        job_id: Uuid,
        status: &str,
        next_attempt_at: Option<DateTime<Utc>>,
        last_error: Option<&str>,
        now: DateTime<Utc>,
    ) {
        let Some(job) = self.jobs.iter_mut().find(|job| job.id == job_id) else {
            return;
        };
        job.status = status.to_string();
        if let Some(next) = next_attempt_at {
            job.next_attempt_at = next;
        }
        job.last_error = last_error.map(str::to_string);
        job.updated_at = now;
        job.claimed_by = None;
        job.claimed_at = None;
        job.lease_expires_at = None;
    }

    pub(crate) fn suppress(&mut self, job: &ReminderJobRow, reason: &str, now: DateTime<Utc>) {
        self.update_job(job.id, "suppressed", None, Some(reason), now);
        self.record_event("reminder_suppressed", Some(&job.stage), Some(reason));
    }

    pub(crate) fn suppress_pending(&mut self, task_id: Uuid, reason: &str, now: DateTime<Utc>) {
        let pending: Vec<Uuid> = self
            .jobs
            .iter()
            .filter(|job| {
                job.task_id == task_id
                    && matches!(
                        job.status.as_str(),
                        "queued" | "claimed" | "provider_accepted"
                    )
            })
            .map(|job| job.id)
            .collect();
        for job_id in pending {
            self.update_job(job_id, "suppressed", None, Some(reason), now);
        }
    }

    pub(crate) fn reconcile(&mut self, now: DateTime<Utc>) {
        let tasks = self.tasks.clone();
        for task in tasks {
            self.reconcile_task(&task, now);
        }
    }

    fn reconcile_task(&mut self, task: &HumanTask, now: DateTime<Utc>) {
        if is_terminal_status(&task.status) {
            self.suppress_pending(task.id, "task_closed", now);
            return;
        }
        if is_paused_status(&task.status) {
            self.suppress_pending(task.id, "task_paused", now);
            return;
        }
        if !needs_owner_followup(&task.status) {
            self.suppress_pending(task.id, "blocked_dependency", now);
            return;
        }
        let Some(due) = task.due_date else {
            self.suppress_pending(task.id, "deadline_cleared", now);
            return;
        };
        let Some(owner) = task.assignee_id else {
            self.suppress_pending(task.id, "unassigned", now);
            return;
        };
        let Some(policy) = self
            .policies
            .iter()
            .find(|policy| policy.task_id == Some(task.id))
            .cloned()
        else {
            self.suppress_pending(task.id, "no_active_policy", now);
            return;
        };
        if !policy.is_active_at(now) {
            self.suppress_pending(task.id, "policy_inactive", now);
            return;
        }
        if task.blocked_by_dependency {
            self.suppress_pending(task.id, "blocked_dependency", now);
            return;
        }
        if !policy.permits_transfer() {
            let obsolete: Vec<Uuid> = self
                .jobs
                .iter()
                .filter(|job| {
                    job.task_id == task.id
                        && job.stage == "redistribute"
                        && matches!(
                            job.status.as_str(),
                            "queued" | "claimed" | "provider_accepted"
                        )
                })
                .map(|job| job.id)
                .collect();
            for job_id in obsolete {
                self.update_job(
                    job_id,
                    "suppressed",
                    None,
                    Some("transfer_not_authorized"),
                    now,
                );
            }
        }
        let plan = plan_reminder_jobs(due, Some(owner), &policy);
        for item in plan {
            let Some(recipient) = item.recipient else {
                continue;
            };
            let stage = item.stage.as_str();
            let existing_index = self.jobs.iter().position(|job| {
                job.task_id == task.id
                    && job.due_revision == task.due_revision
                    && job.recipient_id == recipient
                    && job.policy_id == policy.id
                    && job.stage == stage
            });
            if let Some(index) = existing_index {
                let existing = self.jobs[index].clone();
                let revivable_reason = matches!(
                    existing.last_error.as_deref(),
                    Some(
                        "task_closed"
                            | "task_paused"
                            | "blocked_dependency"
                            | "no_active_policy"
                            | "policy_inactive"
                            | "policy_paused"
                            | "task_cancelled"
                            | "owner_changed"
                            | "unassigned"
                            | "deadline_cleared"
                            | "transfer_not_authorized"
                    )
                );
                let pending = matches!(
                    existing.status.as_str(),
                    "queued" | "claimed" | "provider_accepted"
                );
                let request_changed = existing.scheduled_for != item.scheduled_for
                    || existing.max_attempts != policy.max_attempts;
                let revive = (existing.status == "suppressed" && revivable_reason)
                    || (existing.status == "queued" && request_changed);
                if revive {
                    let reset_attempts = existing.status == "suppressed"
                        || existing.scheduled_for != item.scheduled_for;
                    let job = &mut self.jobs[index];
                    job.status = "queued".to_string();
                    job.scheduled_for = item.scheduled_for;
                    job.next_attempt_at = item.scheduled_for;
                    if reset_attempts {
                        job.attempts = 0;
                    }
                    job.max_attempts = policy.max_attempts;
                    job.last_error = None;
                    job.delivered_at = None;
                    job.updated_at = now;
                    job.claimed_by = None;
                    job.claimed_at = None;
                    job.lease_expires_at = None;
                } else if pending {
                    self.jobs[index].updated_at = now;
                }
                continue;
            }
            self.jobs.push(ReminderJobRow {
                id: Uuid::new_v4(),
                branch_id: task.branch_id,
                task_id: task.id,
                policy_id: policy.id,
                recipient_id: recipient,
                due_revision: task.due_revision,
                stage: stage.to_string(),
                scheduled_for: item.scheduled_for,
                status: "queued".to_string(),
                attempts: 0,
                max_attempts: policy.max_attempts,
                next_attempt_at: item.scheduled_for,
                claimed_by: None,
                claimed_at: None,
                lease_expires_at: None,
                delivered_at: None,
                last_error: None,
                created_at: now,
                updated_at: now,
            });
        }
    }

    /// Mirrors `FOR UPDATE SKIP LOCKED`: only one worker can claim a due job,
    /// while expired leases and provider-accepted replays are reclaimable.
    pub(crate) fn claim(&mut self, worker: &str, now: DateTime<Utc>) -> Option<Uuid> {
        let candidate = self
            .jobs
            .iter()
            .enumerate()
            .filter(|(_, job)| {
                (matches!(job.status.as_str(), "queued" | "provider_accepted")
                    && job.next_attempt_at <= now)
                    || (job.status == "claimed"
                        && job.lease_expires_at.is_some_and(|lease| lease < now))
            })
            .min_by_key(|(_, job)| (job.next_attempt_at, job.scheduled_for))
            .map(|(index, _)| index)?;
        let job = &mut self.jobs[candidate];
        let was_claimed = job.status == "claimed";
        job.status = "claimed".to_string();
        job.claimed_by = Some(worker.to_string());
        job.claimed_at = Some(now);
        job.lease_expires_at = Some(now + Duration::minutes(5));
        if !was_claimed {
            job.attempts += 1;
        }
        job.updated_at = now;
        Some(job.id)
    }

    pub(crate) fn run_worker(&mut self, worker: &str, now: DateTime<Utc>) -> usize {
        let mut processed = 0usize;
        while processed < 64 {
            let Some(job_id) = self.claim(worker, now) else {
                break;
            };
            self.dispatch_claimed(job_id, now);
            processed += 1;
        }
        processed
    }
}
