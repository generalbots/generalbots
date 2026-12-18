//! Dispatch-side half of the #4305 offline fixture: pre-dispatch rechecks,
//! provider fault injection, duplicate suppression and retry/backoff.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::deadline::{add_business_minutes, ReminderPolicy, ReminderStage};
use crate::deadline_delivery::{delivery_key, retry_decision, RetryDecision};
use crate::deadline_store::{stage_requires_owner, ReminderJobRow};
use crate::deadline_test_support::{FakeWorld, HumanTask, VisibleNotification};
use crate::task_api::deadline_rules::{
    is_paused_status, is_terminal_status, needs_owner_followup,
};

impl FakeWorld {
    pub(crate) fn dispatch_claimed(&mut self, job_id: Uuid, now: DateTime<Utc>) {
        let Some(job) = self.jobs.iter().find(|job| job.id == job_id).cloned() else {
            return;
        };
        let Some(task) = self
            .tasks
            .iter()
            .find(|task| task.id == job.task_id && task.branch_id == job.branch_id)
            .cloned()
        else {
            self.suppress(&job, "task_missing", now);
            return;
        };
        if is_terminal_status(&task.status) {
            self.suppress(&job, "task_closed", now);
            return;
        }
        if is_paused_status(&task.status) {
            self.suppress(&job, "task_paused", now);
            return;
        }
        if task.due_date.is_none() {
            self.suppress(&job, "deadline_cleared", now);
            return;
        }
        if task.due_revision != job.due_revision {
            self.suppress(&job, "deadline_changed", now);
            return;
        }
        let Some(policy) = self
            .policies
            .iter()
            .find(|policy| policy.id == job.policy_id)
            .cloned()
        else {
            self.suppress(&job, "policy_missing", now);
            return;
        };
        if !policy.is_active_at(now) {
            self.suppress(&job, "policy_inactive", now);
            return;
        }
        if job.stage == "escalation" && policy.escalation_lead_id != Some(job.recipient_id) {
            self.suppress(&job, "lead_changed", now);
            return;
        }
        if task.assignee_id.is_none() && stage_requires_owner(&job.stage) {
            self.record_event("reminder_unassigned", Some(&job.stage), Some("unassigned"));
            self.route_exception(&job, "unassigned");
            self.suppress(&job, "unassigned", now);
            return;
        }
        if stage_requires_owner(&job.stage) && task.assignee_id != Some(job.recipient_id) {
            self.route_exception(&job, "owner_changed");
            self.suppress(&job, "owner_changed", now);
            return;
        }
        if !needs_owner_followup(&task.status) && job.stage != "escalation" {
            self.route_exception(&job, "blocked_dependency");
            self.suppress(&job, "blocked_dependency", now);
            return;
        }
        if job.stage != "escalation"
            && task
                .response_at
                .is_some_and(|responded| {
                    responded > job.created_at
                        || (job.stage != "followup" && responded == job.created_at)
                })
        {
            self.suppress(&job, "replied", now);
            return;
        }
        match ReminderStage::parse(&job.stage) {
            Some(ReminderStage::Advance)
            | Some(ReminderStage::Grace)
            | Some(ReminderStage::Followup) => {
                if task.blocked_by_dependency {
                    self.suppress(&job, "blocked_dependency", now);
                    return;
                }
                if self.invalid_destinations.contains(&job.recipient_id) {
                    self.route_exception(&job, "invalid_destination");
                    self.retry_or_fail(&job, &policy, "invalid_destination", true, now);
                    return;
                }
                if self.opt_out_recipients.contains(&job.recipient_id) {
                    self.suppress(&job, "recipient_preference", now);
                    return;
                }
                self.send_or_record(&job, &policy, now);
            }
            Some(ReminderStage::Escalation) => {
                self.dispatch_escalation(&job, &task, &policy, now);
            }
            Some(ReminderStage::Redistribute) => {
                if !policy.permits_transfer() {
                    self.suppress(&job, "transfer_not_authorized", now);
                } else if self.opt_out_recipients.contains(&job.recipient_id) {
                    self.suppress(&job, "recipient_preference", now);
                } else {
                    self.send_or_record(&job, &policy, now);
                }
            }
            None => self.suppress(&job, "unknown_stage", now),
        }
    }

    fn dispatch_escalation(
        &mut self,
        job: &ReminderJobRow,
        task: &HumanTask,
        policy: &ReminderPolicy,
        now: DateTime<Utc>,
    ) {
        let grace = self
            .jobs
            .iter()
            .filter(|candidate| {
                candidate.task_id == job.task_id
                    && candidate.due_revision == job.due_revision
                    && candidate.policy_id == job.policy_id
                    && candidate.stage == "grace"
            })
            .max_by_key(|candidate| candidate.created_at)
            .cloned();
        let Some(grace) = grace else {
            self.route_exception(job, "grace_not_delivered");
            self.suppress(job, "grace_not_delivered", now);
            return;
        };
        if grace.status != "delivered" {
            if matches!(
                grace.status.as_str(),
                "queued" | "claimed" | "provider_accepted"
            ) {
                self.defer(job, now + Duration::minutes(5), "grace_pending", now);
                return;
            }
            self.route_exception(job, "grace_not_delivered");
            self.suppress(job, "grace_not_delivered", now);
            return;
        }
        let delivered_at = grace.delivered_at.unwrap_or(now);
        let target = add_business_minutes(
            delivered_at,
            policy.unanswered_business_minutes.max(0),
            policy,
        );
        if now < target {
            self.defer(job, target, "unanswered_interval", now);
            return;
        }
        if task
            .response_at
            .is_some_and(|responded| responded > delivered_at)
        {
            self.suppress(job, "replied", now);
            return;
        }
        if task.blocked_by_dependency {
            self.suppress(job, "blocked_dependency", now);
            return;
        }
        if self.invalid_destinations.contains(&job.recipient_id) {
            self.record_event("escalation_exception", Some("escalation"), Some("no_valid_lead"));
            self.suppress(job, "no_valid_lead", now);
            return;
        }
        if self.opt_out_recipients.contains(&job.recipient_id) {
            self.suppress(job, "recipient_preference", now);
            return;
        }
        self.send_or_record(job, policy, now);
    }

    fn send_or_record(&mut self, job: &ReminderJobRow, policy: &ReminderPolicy, now: DateTime<Utc>) {
        match self.provider_send(job, now) {
            Ok(inserted) => {
                if self.crash_after_provider_acceptance {
                    self.crash_after_provider_acceptance = false;
                    return;
                }
                self.mark_delivered(job, now, !inserted);
            }
            Err(error) => {
                let permanent = matches!(
                    error.as_str(),
                    "invalid_destination" | "notification_not_confirmed" | "provider_refused"
                );
                self.retry_or_fail(job, policy, &error, permanent, now);
            }
        }
    }

    fn provider_send(
        &mut self,
        job: &ReminderJobRow,
        now: DateTime<Utc>,
    ) -> Result<bool, String> {
        if self.invalid_destinations.contains(&job.recipient_id) {
            return Err("invalid_destination".to_string());
        }
        if self.permanent_refusals.contains(&job.recipient_id) {
            return Err("provider_refused".to_string());
        }
        if self.transient_failures_left > 0 {
            self.transient_failures_left -= 1;
            return Err("provider_timeout".to_string());
        }
        let key = delivery_key(job);
        self.update_job(job.id, "provider_accepted", Some(now), None, now);
        let exists = self.notifications.iter().any(|notice| {
            notice.recipient == job.recipient_id
                && notice.kind == "task_reminder"
                && notice.resource_type == "task_reminder"
                && notice.resource_id == key
        });
        if !exists {
            self.notifications.push(VisibleNotification {
                recipient: job.recipient_id,
                kind: "task_reminder",
                resource_type: "task_reminder",
                resource_id: key,
                stage: job.stage.clone(),
                title: format!("Task reminder: {}", job.stage),
                body: format!("Reminder for task {} stage {}", job.task_id, job.stage),
            });
        }
        Ok(!exists)
    }

    fn mark_delivered(&mut self, job: &ReminderJobRow, now: DateTime<Utc>, duplicate: bool) {
        if let Some(stored) = self.jobs.iter_mut().find(|stored| stored.id == job.id) {
            stored.status = "delivered".to_string();
            stored.delivered_at = Some(now);
            stored.last_error = None;
            stored.updated_at = now;
            stored.next_attempt_at = now;
            stored.claimed_by = None;
            stored.claimed_at = None;
            stored.lease_expires_at = None;
        }
        let kind = if duplicate {
            "reminder_duplicate_suppressed"
        } else {
            "reminder_delivered"
        };
        self.record_event(kind, Some(&job.stage), None);
    }

    fn retry_or_fail(
        &mut self,
        job: &ReminderJobRow,
        policy: &ReminderPolicy,
        error: &str,
        permanent: bool,
        now: DateTime<Utc>,
    ) {
        match retry_decision(policy, job.attempts, permanent, now) {
            RetryDecision::Retry { next_attempt_at } => {
                self.update_job(
                    job.id,
                    "queued",
                    Some(next_attempt_at),
                    Some(error),
                    now,
                );
                self.record_event("delivery_failed", Some(&job.stage), Some(error));
            }
            RetryDecision::Fail => {
                self.update_job(job.id, "failed", None, Some(error), now);
                self.record_event("delivery_failed", Some(&job.stage), Some(error));
            }
        }
    }

    fn defer(
        &mut self,
        job: &ReminderJobRow,
        next: DateTime<Utc>,
        reason: &str,
        now: DateTime<Utc>,
    ) {
        if let Some(stored) = self.jobs.iter_mut().find(|stored| stored.id == job.id) {
            stored.attempts = stored.attempts.saturating_sub(1).max(0);
        }
        self.update_job(job.id, "queued", Some(next), Some(reason), now);
        self.record_event("escalation_waiting", Some(&job.stage), Some(reason));
    }

    fn route_exception(&mut self, job: &ReminderJobRow, reason: &str) {
        self.record_event("reminder_exception_routed", Some(&job.stage), Some(reason));
    }
}
