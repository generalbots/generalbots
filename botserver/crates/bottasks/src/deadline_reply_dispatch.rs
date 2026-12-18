//! Dispatch-side half of the #4304 offline timeline fixture.

use chrono::{DateTime, Duration, Utc};
use uuid::Uuid;

use crate::deadline::{add_business_minutes, ReminderPolicy, ReminderStage};
use crate::deadline_delivery::{
    delivery_key, render_escalation_sections, render_reminder_notification, retry_decision,
    NotificationDraft, NotificationSink, RetryDecision,
};
use crate::deadline_store::{stage_requires_owner, ReminderJobRow};
use crate::task_api::deadline_rules::{
    is_paused_status, is_terminal_status, needs_owner_followup,
};
use crate::deadline_reply_timeline_fixture::{
    CapturedNotificationSink, SimTask, TimelineWorld,
};

impl TimelineWorld {
    pub(crate) fn dispatch(&mut self, job_id: Uuid, now: DateTime<Utc>, sink: &mut CapturedNotificationSink) {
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
            self.suppress(&job, "unassigned", now);
            return;
        }
        if stage_requires_owner(&job.stage) && task.assignee_id != Some(job.recipient_id) {
            self.suppress(&job, "owner_changed", now);
            return;
        }
        if !needs_owner_followup(&task.status) && job.stage != "escalation" {
            self.suppress(&job, "blocked_dependency", now);
            return;
        }
        if job.stage != "escalation"
            && task.response_at.is_some_and(|at| {
                at > job.created_at || (job.stage != "followup" && at == job.created_at)
            })
        {
            self.suppress(&job, "replied", now);
            return;
        }
        match ReminderStage::parse(&job.stage) {
            Some(ReminderStage::Advance)
            | Some(ReminderStage::Grace)
            | Some(ReminderStage::Followup) => {
                if task.blocker.as_ref().is_some_and(|blocker| blocker.incomplete) {
                    self.suppress(&job, "blocked_dependency", now);
                    return;
                }
                self.send_job(&job, &task, &policy, now, sink);
            }
            Some(ReminderStage::Escalation) => {
                self.dispatch_escalation(&job, &task, &policy, now, sink);
            }
            Some(ReminderStage::Redistribute) => {
                self.suppress(&job, "transfer_not_authorized", now);
            }
            None => self.suppress(&job, "unknown_stage", now),
        }
    }

    fn latest_response_after(&self, task_id: Uuid, after: DateTime<Utc>) -> bool {
        self.tasks
            .iter()
            .find(|task| task.id == task_id)
            .and_then(|task| task.response_at)
            .is_some_and(|at| at > after)
    }

    fn dispatch_escalation(
        &mut self,
        job: &ReminderJobRow,
        task: &SimTask,
        policy: &ReminderPolicy,
        now: DateTime<Utc>,
        sink: &mut CapturedNotificationSink,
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
        if self.latest_response_after(task.id, delivered_at) {
            self.suppress(job, "replied", now);
            return;
        }
        if task.blocker.as_ref().is_some_and(|blocker| blocker.incomplete) {
            self.suppress(job, "blocked_dependency", now);
            return;
        }
        self.send_job(job, task, policy, now, sink);
    }

    fn send_job(
        &mut self,
        job: &ReminderJobRow,
        task: &SimTask,
        policy: &ReminderPolicy,
        now: DateTime<Utc>,
        sink: &mut CapturedNotificationSink,
    ) {
        let locale = self.locale_of(job.recipient_id);
        let due = self.due_text(task.id);
        let timezone = task.due_timezone.as_str();
        let (title, body) = if job.stage == "escalation" {
            let grace_delivered = self
                .jobs
                .iter()
                .filter(|candidate| {
                    candidate.task_id == task.id && candidate.stage == "grace"
                })
                .filter_map(|candidate| candidate.delivered_at)
                .max();
            let latest_kind = task.replies.last().map(|reply| reply.kind);
            let blocker_label = match &task.blocker {
                Some(blocker) if blocker.incomplete => blocker.title.clone(),
                _ => botlib::i18n::translate(&locale, "tasks-reminder-none", &[]),
            };
            let sections = render_escalation_sections(
                &locale,
                latest_kind,
                grace_delivered,
                now,
                task.status.as_str(),
                due.as_str(),
                timezone,
                blocker_label.as_str(),
            );
            render_reminder_notification(
                &locale,
                &task.title,
                due.as_str(),
                timezone,
                job.stage.as_str(),
                Some((sections.0.as_str(), sections.1.as_str(), sections.2.as_str())),
            )
        } else {
            render_reminder_notification(
                &locale,
                &task.title,
                due.as_str(),
                timezone,
                job.stage.as_str(),
                None,
            )
        };
        let draft = NotificationDraft {
            recipient: job.recipient_id,
            kind: "task_reminder",
            resource_type: "task_reminder",
            resource_id: delivery_key(job),
            title,
            body,
            deep_app: "tasks",
            deep_params: "{}".to_string(),
        };
        if let Some(stored) = self.jobs.iter_mut().find(|stored| stored.id == job.id) {
            stored.status = "provider_accepted".to_string();
            stored.updated_at = now;
        }
        match sink.deliver(&draft) {
            Ok(inserted) => {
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
                self.events.push(if inserted {
                    "reminder_delivered".to_string()
                } else {
                    "reminder_duplicate_suppressed".to_string()
                });
            }
            Err(error) => self.retry_or_fail(job, policy, &error, false, now),
        }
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
                self.update_job(job.id, "queued", Some(next_attempt_at), Some(error), now);
                self.events
                    .push(format!("delivery_failed:{}:{error}", job.stage));
            }
            RetryDecision::Fail => {
                self.update_job(job.id, "failed", None, Some(error), now);
                self.events
                    .push(format!("delivery_failed:{}:{error}", job.stage));
            }
        }
    }

    fn defer(&mut self, job: &ReminderJobRow, next: DateTime<Utc>, reason: &str, now: DateTime<Utc>) {
        if let Some(stored) = self.jobs.iter_mut().find(|stored| stored.id == job.id) {
            stored.attempts = stored.attempts.saturating_sub(1).max(0);
        }
        self.update_job(job.id, "queued", Some(next), Some(reason), now);
        self.events
            .push(format!("deferred:{}:{reason}", job.stage));
    }

}
