//! Reply, ETA review, blocker routing and lifecycle actions for the #4304
//! offline timeline fixture.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::deadline_delivery::{NotificationDraft, NotificationSink};
use crate::deadline_store::ReminderJobRow;
use crate::deadline_reply_timeline_fixture::{
    CapturedNotificationSink, SimBlocker, SimReply, TimelineWorld,
};
use crate::task_api::deadline_rules::is_terminal_status;

impl TimelineWorld {
    pub(crate) fn schedule_followup(&mut self, task_id: Uuid, owner: Uuid, eta: DateTime<Utc>, now: DateTime<Utc>) {
        let Some(task) = self.tasks.iter().find(|task| task.id == task_id) else {
            return;
        };
        let Some(policy) = self.policy_for_task(task_id).cloned() else {
            return;
        };
        let revision = task.due_revision;
        let job = ReminderJobRow {
            id: Uuid::new_v4(),
            branch_id: task.branch_id,
            task_id,
            policy_id: policy.id,
            recipient_id: owner,
            due_revision: revision,
            stage: "followup".to_string(),
            scheduled_for: eta,
            status: "queued".to_string(),
            attempts: 0,
            max_attempts: policy.max_attempts,
            next_attempt_at: eta,
            claimed_by: None,
            claimed_at: None,
            lease_expires_at: None,
            delivered_at: None,
            last_error: None,
            created_at: now,
            updated_at: now,
        };
        if let Some(index) = self.jobs.iter().position(|existing| {
            existing.task_id == task_id
                && existing.stage == "followup"
                && existing.due_revision == revision
        }) {
            self.jobs[index] = job;
        } else {
            self.jobs.push(job);
        }
    }

    pub(crate) fn submit_reply(
        &mut self,
        task_id: Uuid,
        actor: Uuid,
        request_id: &str,
        kind: &'static str,
        at: DateTime<Utc>,
        proposed_eta: Option<DateTime<Utc>>,
        expected_revision: i32,
        sink: &mut CapturedNotificationSink,
    ) -> Result<bool, String> {
        let blocker = {
            let task = self
                .tasks
                .iter()
                .find(|task| task.id == task_id)
                .ok_or_else(|| "task_missing".to_string())?;
            if is_terminal_status(&task.status) {
                return Err("task_closed".to_string());
            }
            if task.assignee_id != Some(actor) {
                return Err("former_owner".to_string());
            }
            if task.due_revision != expected_revision {
                return Err("reminder_expired".to_string());
            }
            if task
                .replies
                .iter()
                .any(|reply| reply.request_id == request_id)
            {
                return Ok(false);
            }
            task.blocker.clone()
        };
        {
            let task = self
                .tasks
                .iter_mut()
                .find(|task| task.id == task_id)
                .ok_or_else(|| "task_missing".to_string())?;
            task.replies.push(SimReply {
                request_id: request_id.to_string(),
                kind,
                at,
                proposed_eta,
                decision: "pending",
                decided_by: None,
            });
            task.response_at = Some(at);
            task.audit.push(format!("reply:{kind}:{request_id}"));
        }
        match kind {
            "acknowledge" => {
                self.suppress_pending(task_id, "replied", at);
            }
            "eta" => {
                self.suppress_pending(task_id, "replied", at);
                if let Some(eta) = proposed_eta {
                    self.schedule_followup(task_id, actor, eta, at);
                }
            }
            "blocker" => {
                self.suppress_pending(task_id, "blocked_dependency", at);
                if let Some(blocker) = blocker {
                    if let Some(owner) = blocker.blocker_owner {
                        let locale = self.locale_of(owner);
                        let title =
                            botlib::i18n::translate(&locale, "tasks-reminder-title", &[]);
                        let due = self.due_text(task_id);
                        let timezone = self.task(task_id).due_timezone.clone();
                        let body = botlib::i18n::translate(
                            &locale,
                            "tasks-blocker-request-body",
                            &[
                                ("task", blocker.title.as_str()),
                                ("due", due.as_str()),
                                ("timezone", timezone.as_str()),
                            ],
                        );
                        let draft = NotificationDraft {
                            recipient: owner,
                            kind: "task_blocker_request",
                            resource_type: "task_blocker_request",
                            resource_id: format!("task:{task_id}:response:{request_id}"),
                            title,
                            body,
                            deep_app: "tasks",
                            deep_params: "{}".to_string(),
                        };
                        if sink.deliver(&draft).unwrap_or(false) {
                            self.events
                                .push(format!("blocker_routed:{}", blocker.blocker_task_id));
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(true)
    }

    pub(crate) fn review_eta(
        &mut self,
        task_id: Uuid,
        reviewer: Uuid,
        accept: bool,
        now: DateTime<Utc>,
    ) -> Result<(), String> {
        let (index, eta) = {
            let task = self
                .tasks
                .iter()
                .find(|task| task.id == task_id)
                .ok_or_else(|| "task_missing".to_string())?;
            let index = task
                .replies
                .iter()
                .rposition(|reply| reply.kind == "eta" && reply.decision == "pending")
                .ok_or_else(|| "no_pending_eta".to_string())?;
            let eta = task.replies[index]
                .proposed_eta
                .ok_or_else(|| "missing_eta".to_string())?;
            (index, eta)
        };
        if accept {
            {
                let task = self
                    .tasks
                    .iter_mut()
                    .find(|task| task.id == task_id)
                    .ok_or_else(|| "task_missing".to_string())?;
                task.replies[index].decision = "accepted";
                task.replies[index].decided_by = Some(reviewer);
                task.due_date = Some(eta);
                task.due_revision += 1;
                task.audit.push(format!("eta_accepted:{reviewer}"));
            }
            self.suppress_pending(task_id, "deadline_changed", now);
        } else {
            {
                let task = self
                    .tasks
                    .iter_mut()
                    .find(|task| task.id == task_id)
                    .ok_or_else(|| "task_missing".to_string())?;
                task.replies[index].decision = "rejected";
                task.replies[index].decided_by = Some(reviewer);
                task.audit.push(format!("eta_rejected:{reviewer}"));
            }
            let followup_ids: Vec<Uuid> = self
                .jobs
                .iter()
                .filter(|job| {
                    job.task_id == task_id
                        && job.stage == "followup"
                        && matches!(
                            job.status.as_str(),
                            "queued" | "claimed" | "provider_accepted"
                        )
                })
                .map(|job| job.id)
                .collect();
            for job_id in followup_ids {
                self.update_job(job_id, "suppressed", None, Some("eta_rejected"), now);
            }
        }
        Ok(())
    }

    pub(crate) fn attach_blocker(
        &mut self,
        task_id: Uuid,
        blocker_task_id: Uuid,
        blocker_owner: Option<Uuid>,
        title: &str,
    ) {
        if let Some(task) = self.tasks.iter_mut().find(|task| task.id == task_id) {
            task.blocker = Some(SimBlocker {
                blocker_task_id,
                blocker_owner,
                title: title.to_string(),
                incomplete: true,
            });
        }
    }

    pub(crate) fn clear_dependency(&mut self, task_id: Uuid, now: DateTime<Utc>) {
        if let Some(task) = self.tasks.iter_mut().find(|task| task.id == task_id) {
            if let Some(blocker) = task.blocker.as_mut() {
                blocker.incomplete = false;
            }
            task.audit.push("dependency_cleared".to_string());
        }
        self.reconcile(now);
    }

    pub(crate) fn reassign(&mut self, task_id: Uuid, new_owner: Uuid, now: DateTime<Utc>) {
        if let Some(task) = self.tasks.iter_mut().find(|task| task.id == task_id) {
            task.assignee_id = Some(new_owner);
            task.audit.push(format!("reassigned:{new_owner}"));
        }
        self.suppress_pending(task_id, "owner_changed", now);
    }

    pub(crate) fn close_task(&mut self, task_id: Uuid, now: DateTime<Utc>) {
        if let Some(task) = self.tasks.iter_mut().find(|task| task.id == task_id) {
            task.status = "done".to_string();
            task.audit.push("closed".to_string());
        }
        self.suppress_pending(task_id, "task_closed", now);
    }

    pub(crate) fn reopen_task(&mut self, task_id: Uuid, now: DateTime<Utc>) {
        if let Some(task) = self.tasks.iter_mut().find(|task| task.id == task_id) {
            task.status = "open".to_string();
            task.audit.push("reopened".to_string());
        }
        self.reconcile(now);
    }
}
