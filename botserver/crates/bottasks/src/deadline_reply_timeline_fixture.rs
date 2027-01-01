//! Deterministic fake-clock, two-owner and captured-sink fixture for the
//! #4304 reply/escalation timeline. Offline tests only; no production writes.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use uuid::Uuid;

use botlib::i18n::Locale;

use crate::deadline::{plan_reminder_jobs, ReminderPolicy};
use crate::deadline_delivery::{NotificationDraft, NotificationSink};
use crate::deadline_store::ReminderJobRow;
use crate::task_api::deadline_rules::{
    is_paused_status, is_terminal_status, needs_owner_followup,
};

pub(crate) fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .expect("valid UTC instant")
}

pub(crate) fn policy(branch_id: Uuid, lead: Option<Uuid>, mode: &str) -> ReminderPolicy {
    ReminderPolicy {
        id: Uuid::new_v4(),
        branch_id,
        task_id: None,
        project_id: None,
        scope: "task".to_string(),
        status: "active".to_string(),
        mode: mode.to_string(),
        advance_minutes: 60,
        grace_minutes: 30,
        max_attempts: 3,
        retry_backoff_seconds: 300,
        timezone: "UTC".to_string(),
        workday_start_minute: 540,
        workday_end_minute: 1020,
        weekend_days: vec![0, 6],
        holidays: vec![NaiveDate::from_ymd_opt(2026, 12, 21).expect("holiday")],
        escalation_lead_id: lead,
        unanswered_business_minutes: 480,
        pause_at: None,
        expires_at: None,
        approved_by: None,
    }
}
#[derive(Debug, Clone)]
pub(crate) struct FakeClock {
    pub(crate) now: DateTime<Utc>,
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
pub(crate) struct SimReply {
    pub(crate) request_id: String,
    pub(crate) kind: &'static str,
    pub(crate) at: DateTime<Utc>,
    pub(crate) proposed_eta: Option<DateTime<Utc>>,
    pub(crate) decision: &'static str,
    pub(crate) decided_by: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub(crate) struct SimBlocker {
    pub(crate) blocker_task_id: Uuid,
    pub(crate) blocker_owner: Option<Uuid>,
    pub(crate) title: String,
    pub(crate) incomplete: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct SimTask {
    pub(crate) id: Uuid,
    pub(crate) branch_id: Uuid,
    pub(crate) title: String,
    pub(crate) status: String,
    pub(crate) assignee_id: Option<Uuid>,
    pub(crate) due_date: Option<DateTime<Utc>>,
    pub(crate) original_due_date: Option<DateTime<Utc>>,
    pub(crate) due_timezone: String,
    pub(crate) due_revision: i32,
    pub(crate) response_at: Option<DateTime<Utc>>,
    pub(crate) replies: Vec<SimReply>,
    pub(crate) blocker: Option<SimBlocker>,
    pub(crate) audit: Vec<String>,
}

#[derive(Default)]
pub(crate) struct CapturedNotificationSink {
    pub(crate) notices: Vec<NotificationDraft>,
    pub(crate) fail_next: bool,
}

impl NotificationSink for CapturedNotificationSink {
    fn deliver(&mut self, notice: &NotificationDraft) -> Result<bool, String> {
        if self.fail_next {
            self.fail_next = false;
            return Err("provider_timeout".to_string());
        }
        let exists = self.notices.iter().any(|existing| {
            existing.recipient == notice.recipient
                && existing.kind == notice.kind
                && existing.resource_type == notice.resource_type
                && existing.resource_id == notice.resource_id
        });
        if exists {
            return Ok(false);
        }
        self.notices.push(notice.clone());
        Ok(true)
    }
}

pub(crate) struct TimelineWorld {
    pub(crate) clock: FakeClock,
    pub(crate) tasks: Vec<SimTask>,
    pub(crate) policies: Vec<ReminderPolicy>,
    pub(crate) jobs: Vec<ReminderJobRow>,
    pub(crate) locales: HashMap<Uuid, Locale>,
    pub(crate) events: Vec<String>,
}

impl TimelineWorld {
    pub(crate) fn new(clock: FakeClock) -> Self {
        Self {
            clock,
            tasks: Vec::new(),
            policies: Vec::new(),
            jobs: Vec::new(),
            locales: HashMap::new(),
            events: Vec::new(),
        }
    }

    pub(crate) fn add_task(&mut self, branch_id: Uuid, owner: Uuid, due: DateTime<Utc>, title: &str) -> Uuid {
        let id = Uuid::new_v4();
        self.tasks.push(SimTask {
            id,
            branch_id,
            title: title.to_string(),
            status: "open".to_string(),
            assignee_id: Some(owner),
            due_date: Some(due),
            original_due_date: Some(due),
            due_timezone: "UTC".to_string(),
            due_revision: 1,
            response_at: None,
            replies: Vec::new(),
            blocker: None,
            audit: Vec::new(),
        });
        id
    }

    /// Adds a human task with no deadline so release checks can cover missing
    /// deadlines alongside scaled workloads. Reconciliation must suppress any
    /// previously queued reminder and schedule nothing new.
    pub(crate) fn add_task_without_deadline(
        &mut self,
        branch_id: Uuid,
        owner: Uuid,
        title: &str,
    ) -> Uuid {
        let now = self.clock.now();
        let id = self.add_task(branch_id, owner, now, title);
        if let Some(task) = self.tasks.iter_mut().find(|task| task.id == id) {
            task.due_date = None;
            task.original_due_date = None;
        }
        id
    }

    pub(crate) fn task_mut(&mut self, task_id: Uuid) -> &mut SimTask {
        self.tasks
            .iter_mut()
            .find(|task| task.id == task_id)
            .expect("fixture task")
    }

    pub(crate) fn add_policy(&mut self, mut policy: ReminderPolicy, task_id: Uuid) -> Uuid {
        policy.task_id = Some(task_id);
        let id = policy.id;
        self.policies.push(policy);
        id
    }

    pub(crate) fn task(&self, task_id: Uuid) -> &SimTask {
        self.tasks
            .iter()
            .find(|task| task.id == task_id)
            .expect("fixture task")
    }

    pub(crate) fn policy_for_task(&self, task_id: Uuid) -> Option<&ReminderPolicy> {
        self.policies
            .iter()
            .find(|policy| policy.task_id == Some(task_id))
    }

    pub(crate) fn locale_of(&self, user_id: Uuid) -> Locale {
        self.locales.get(&user_id).cloned().unwrap_or_default()
    }

    pub(crate) fn due_text(&self, task_id: Uuid) -> String {
        let task = self.task(task_id);
        let due = task.due_date.unwrap_or_else(|| self.clock.now());
        format!(
            "{} {}",
            due.format("%Y-%m-%d %H:%M"),
            task.due_timezone.as_str()
        )
    }

    pub(crate) fn job(&self, task_id: Uuid, stage: &str) -> Option<&ReminderJobRow> {
        self.jobs
            .iter()
            .rev()
            .find(|job| job.task_id == task_id && job.stage == stage)
    }

    pub(crate) fn pending_for_task(&self, task_id: Uuid) -> usize {
        self.jobs
            .iter()
            .filter(|job| {
                job.task_id == task_id
                    && matches!(
                        job.status.as_str(),
                        "queued" | "claimed" | "provider_accepted"
                    )
            })
            .count()
    }

    pub(crate) fn update_job(
        &mut self,
        job_id: Uuid,
        status: &str,
        next_attempt_at: Option<DateTime<Utc>>,
        last_error: Option<&str>,
        now: DateTime<Utc>,
    ) {
        if let Some(job) = self.jobs.iter_mut().find(|job| job.id == job_id) {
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
    }

    pub(crate) fn suppress(&mut self, job: &ReminderJobRow, reason: &str, now: DateTime<Utc>) {
        self.update_job(job.id, "suppressed", None, Some(reason), now);
        self.events
            .push(format!("suppressed:{}:{reason}", job.stage));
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

    pub(crate) fn reconcile_task(&mut self, task: &SimTask, now: DateTime<Utc>) {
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
        if task.blocker.as_ref().is_some_and(|blocker| blocker.incomplete) {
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
        let Some(policy) = self.policy_for_task(task.id).cloned() else {
            self.suppress_pending(task.id, "no_active_policy", now);
            return;
        };
        if !policy.is_active_at(now) {
            self.suppress_pending(task.id, "policy_inactive", now);
            return;
        }
        let plan = plan_reminder_jobs(due, Some(owner), &policy);
        for item in plan {
            let Some(recipient) = item.recipient else {
                continue;
            };
            let stage = item.stage.as_str();
            let existing = self.jobs.iter().position(|job| {
                job.task_id == task.id
                    && job.due_revision == task.due_revision
                    && job.recipient_id == recipient
                    && job.policy_id == policy.id
                    && job.stage == stage
            });
            if let Some(index) = existing {
                let job = self.jobs[index].clone();
                let revive = job.status == "suppressed"
                    && matches!(
                        job.last_error.as_deref(),
                        Some(
                            "task_closed"
                                | "task_paused"
                                | "blocked_dependency"
                                | "owner_changed"
                                | "task_cancelled"
                        )
                    );
                let reschedule = job.status == "queued"
                    && (job.scheduled_for != item.scheduled_for
                        || job.max_attempts != policy.max_attempts);
                if revive || reschedule {
                    let stored = &mut self.jobs[index];
                    stored.status = "queued".to_string();
                    stored.scheduled_for = item.scheduled_for;
                    stored.next_attempt_at = item.scheduled_for;
                    stored.max_attempts = policy.max_attempts;
                    stored.attempts = 0;
                    stored.last_error = None;
                    stored.delivered_at = None;
                    stored.updated_at = now;
                    if revive {
                        stored.created_at = now;
                    }
                    stored.claimed_by = None;
                    stored.claimed_at = None;
                    stored.lease_expires_at = None;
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

    pub(crate) fn run_worker(&mut self, worker: &str, now: DateTime<Utc>, sink: &mut CapturedNotificationSink) -> usize {
        let mut processed = 0usize;
        while processed < 64 {
            let Some(job_id) = self.claim(worker, now) else {
                break;
            };
            self.dispatch(job_id, now, sink);
            processed += 1;
        }
        processed
    }
}
