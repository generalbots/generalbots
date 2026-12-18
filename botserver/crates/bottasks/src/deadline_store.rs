//! Durable policy, reminder-job reconciliation and audit storage for human
//! Tasks (#4301/#4304/#4305).

use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Int4, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::deadline::{
    add_business_minutes, parse_timezone, plan_reminder_jobs, ReminderPolicy, ReminderStage,
    ResolvedDeadline,
};
use crate::schema::tasks;
use crate::state::TasksState;
use crate::task_api::deadline_rules::{
    is_paused_status, is_terminal_status, needs_owner_followup,
};
use crate::types::Task;

#[derive(Debug, Clone)]
pub struct ReminderJobRow {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub task_id: Uuid,
    pub policy_id: Uuid,
    pub recipient_id: Uuid,
    pub due_revision: i32,
    pub stage: String,
    pub scheduled_for: DateTime<Utc>,
    pub status: String,
    pub attempts: i32,
    pub max_attempts: i32,
    pub next_attempt_at: DateTime<Utc>,
    pub claimed_by: Option<String>,
    pub claimed_at: Option<DateTime<Utc>>,
    pub lease_expires_at: Option<DateTime<Utc>>,
    pub delivered_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(QueryableByName)]
struct PolicyRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    task_id: Option<Uuid>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    project_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    scope: String,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Text)]
    mode: String,
    #[diesel(sql_type = Int4)]
    advance_minutes: i32,
    #[diesel(sql_type = Int4)]
    grace_minutes: i32,
    #[diesel(sql_type = Int4)]
    max_attempts: i32,
    #[diesel(sql_type = Int4)]
    retry_backoff_seconds: i32,
    #[diesel(sql_type = Text)]
    timezone: String,
    #[diesel(sql_type = Int4)]
    workday_start_minute: i32,
    #[diesel(sql_type = Int4)]
    workday_end_minute: i32,
    #[diesel(sql_type = Jsonb)]
    weekend_days: Value,
    #[diesel(sql_type = Jsonb)]
    holidays: Value,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    escalation_lead_id: Option<Uuid>,
    #[diesel(sql_type = Int4)]
    unanswered_business_minutes: i32,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pause_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    expires_at: Option<DateTime<Utc>>,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    approved_by: Option<Uuid>,
}

fn parse_weekend(value: &Value) -> Vec<u32> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_u64)
                .filter(|day| *day <= 6)
                .map(|day| day as u32)
                .collect()
        })
        .unwrap_or_else(|| vec![0, 6])
}

fn parse_holidays(value: &Value) -> Vec<NaiveDate> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .filter_map(|raw| NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d").ok())
                .collect()
        })
        .unwrap_or_default()
}

impl PolicyRow {
    fn into_policy(self) -> ReminderPolicy {
        ReminderPolicy {
            id: self.id,
            branch_id: self.branch_id,
            task_id: self.task_id,
            project_id: self.project_id,
            scope: self.scope,
            status: self.status,
            mode: self.mode,
            advance_minutes: i64::from(self.advance_minutes),
            grace_minutes: i64::from(self.grace_minutes),
            max_attempts: self.max_attempts,
            retry_backoff_seconds: i64::from(self.retry_backoff_seconds),
            timezone: self.timezone,
            workday_start_minute: self.workday_start_minute,
            workday_end_minute: self.workday_end_minute,
            weekend_days: parse_weekend(&self.weekend_days),
            holidays: parse_holidays(&self.holidays),
            escalation_lead_id: self.escalation_lead_id,
            unanswered_business_minutes: i64::from(self.unanswered_business_minutes),
            pause_at: self.pause_at,
            expires_at: self.expires_at,
            approved_by: self.approved_by,
        }
    }
}

const POLICY_COLUMNS: &str = "id, branch_id, task_id, project_id, scope, status, mode, \
     advance_minutes, grace_minutes, max_attempts, retry_backoff_seconds, timezone, \
     workday_start_minute, workday_end_minute, weekend_days, holidays, \
     escalation_lead_id, unanswered_business_minutes, pause_at, expires_at, approved_by";

pub(crate) fn load_policy_by_id(
    conn: &mut PgConnection,
    policy_id: Uuid,
) -> Result<Option<ReminderPolicy>, String> {
    let sql = format!("SELECT {POLICY_COLUMNS} FROM task_reminder_policies WHERE id = $1");
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(policy_id)
        .get_result::<PolicyRow>(conn)
        .optional()
        .map(|row| row.map(PolicyRow::into_policy))
        .map_err(|error| format!("Policy query error: {error}"))
}

/// Resolves the most specific active policy for a task: task, then project,
/// then branch default. A missing policy means no reminders are authorized.
pub(crate) fn load_policy_for_task(
    conn: &mut PgConnection,
    task: &Task,
) -> Result<Option<ReminderPolicy>, String> {
    let sql = format!(
        "SELECT {POLICY_COLUMNS} FROM task_reminder_policies \
         WHERE branch_id = $1 AND status = 'active' \
           AND (task_id = $2 OR (task_id IS NULL AND project_id IS NOT NULL AND project_id = $3) \
                OR (task_id IS NULL AND project_id IS NULL AND scope = 'branch')) \
         ORDER BY CASE WHEN task_id = $2 THEN 0 WHEN project_id = $3 THEN 1 ELSE 2 END, \
                  created_at DESC LIMIT 1"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(task.branch_id)
        .bind::<SqlUuid, _>(task.id)
        .bind::<Nullable<SqlUuid>, _>(task.project_id)
        .get_result::<PolicyRow>(conn)
        .optional()
        .map(|row| row.map(PolicyRow::into_policy))
        .map_err(|error| format!("Policy query error: {error}"))
}

pub(crate) fn list_policies_for_task(
    conn: &mut PgConnection,
    task_id: Uuid,
    branch_id: Uuid,
) -> Result<Vec<ReminderPolicy>, String> {
    let sql = format!(
        "SELECT {POLICY_COLUMNS} FROM task_reminder_policies \
         WHERE task_id = $1 AND branch_id = $2 ORDER BY created_at DESC"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(task_id)
        .bind::<SqlUuid, _>(branch_id)
        .load::<PolicyRow>(conn)
        .map(|rows| rows.into_iter().map(PolicyRow::into_policy).collect())
        .map_err(|error| format!("Policy query error: {error}"))
}

/// Inserts or updates the task-scoped policy, returning the persisted id.
pub(crate) fn save_policy(
    conn: &mut PgConnection,
    policy: &ReminderPolicy,
    actor_id: Option<Uuid>,
) -> Result<Uuid, String> {
    let existing: Option<Uuid> = diesel::sql_query(
        "SELECT id FROM task_reminder_policies \
         WHERE branch_id = $1 AND task_id = $2 AND scope = 'task' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(policy.branch_id)
    .bind::<Nullable<SqlUuid>, _>(policy.task_id)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Policy query error: {error}"))?
    .map(|row| row.id);

    let weekend = serde_json::to_value(&policy.weekend_days)
        .map_err(|error| format!("Policy encode error: {error}"))?;
    let holidays: Vec<String> = policy
        .holidays
        .iter()
        .map(|date| date.format("%Y-%m-%d").to_string())
        .collect();
    let holidays_json = serde_json::to_value(holidays)
        .map_err(|error| format!("Policy encode error: {error}"))?;
    let now = Utc::now();
    let approver = actor_id.or(policy.approved_by);
    match existing {
        Some(id) => {
            diesel::sql_query(
                "UPDATE task_reminder_policies SET \
                   project_id = $2, scope = $3, status = $4, mode = $5, \
                   advance_minutes = $6, grace_minutes = $7, max_attempts = $8, \
                   retry_backoff_seconds = $9, timezone = $10, workday_start_minute = $11, \
                   workday_end_minute = $12, weekend_days = $13::jsonb, holidays = $14::jsonb, \
                   escalation_lead_id = $15, unanswered_business_minutes = $16, \
                   pause_at = $17, expires_at = $18, approved_by = $19, updated_at = $20 \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(id)
            .bind::<Nullable<SqlUuid>, _>(policy.project_id)
            .bind::<Text, _>(&policy.scope)
            .bind::<Text, _>(&policy.status)
            .bind::<Text, _>(&policy.mode)
            .bind::<Int4, _>(policy.advance_minutes as i32)
            .bind::<Int4, _>(policy.grace_minutes as i32)
            .bind::<Int4, _>(policy.max_attempts)
            .bind::<Int4, _>(policy.retry_backoff_seconds as i32)
            .bind::<Text, _>(&policy.timezone)
            .bind::<Int4, _>(policy.workday_start_minute)
            .bind::<Int4, _>(policy.workday_end_minute)
            .bind::<Text, _>(weekend.to_string())
            .bind::<Text, _>(holidays_json.to_string())
            .bind::<Nullable<SqlUuid>, _>(policy.escalation_lead_id)
            .bind::<Int4, _>(policy.unanswered_business_minutes as i32)
            .bind::<Nullable<Timestamptz>, _>(policy.pause_at)
            .bind::<Nullable<Timestamptz>, _>(policy.expires_at)
            .bind::<Nullable<SqlUuid>, _>(approver)
            .bind::<Timestamptz, _>(now)
            .execute(conn)
            .map_err(|error| format!("Policy update error: {error}"))?;
            Ok(id)
        }
        None => {
            diesel::sql_query(
                "INSERT INTO task_reminder_policies \
                 (id, branch_id, task_id, project_id, scope, status, mode, advance_minutes, \
                  grace_minutes, max_attempts, retry_backoff_seconds, timezone, \
                  workday_start_minute, workday_end_minute, weekend_days, holidays, \
                  escalation_lead_id, unanswered_business_minutes, pause_at, expires_at, \
                  approved_by, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, \
                         $15::jsonb, $16::jsonb, $17, $18, $19, $20, $21, $22, $22)",
            )
            .bind::<SqlUuid, _>(policy.id)
            .bind::<SqlUuid, _>(policy.branch_id)
            .bind::<Nullable<SqlUuid>, _>(policy.task_id)
            .bind::<Nullable<SqlUuid>, _>(policy.project_id)
            .bind::<Text, _>(&policy.scope)
            .bind::<Text, _>(&policy.status)
            .bind::<Text, _>(&policy.mode)
            .bind::<Int4, _>(policy.advance_minutes as i32)
            .bind::<Int4, _>(policy.grace_minutes as i32)
            .bind::<Int4, _>(policy.max_attempts)
            .bind::<Int4, _>(policy.retry_backoff_seconds as i32)
            .bind::<Text, _>(&policy.timezone)
            .bind::<Int4, _>(policy.workday_start_minute)
            .bind::<Int4, _>(policy.workday_end_minute)
            .bind::<Text, _>(weekend.to_string())
            .bind::<Text, _>(holidays_json.to_string())
            .bind::<Nullable<SqlUuid>, _>(policy.escalation_lead_id)
            .bind::<Int4, _>(policy.unanswered_business_minutes as i32)
            .bind::<Nullable<Timestamptz>, _>(policy.pause_at)
            .bind::<Nullable<Timestamptz>, _>(policy.expires_at)
            .bind::<Nullable<SqlUuid>, _>(approver)
            .bind::<Timestamptz, _>(now)
            .execute(conn)
            .map_err(|error| format!("Policy insert error: {error}"))?;
            Ok(policy.id)
        }
    }
}

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

/// Writes an auditable event. Detail must already be a JSON object.
pub(crate) fn record_event(
    conn: &mut PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
    actor_id: Option<Uuid>,
    event_type: &str,
    detail: Value,
) -> Result<(), String> {
    diesel::sql_query(
        "INSERT INTO task_deadline_events \
         (branch_id, task_id, actor_id, event_type, detail) VALUES ($1, $2, $3, $4, $5::jsonb)",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(task_id)
    .bind::<Nullable<SqlUuid>, _>(actor_id)
    .bind::<Text, _>(event_type)
    .bind::<Text, _>(detail.to_string())
    .execute(conn)
    .map_err(|error| format!("Event insert error: {error}"))?;
    Ok(())
}

pub(crate) fn record_event_once(
    conn: &mut PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
    actor_id: Option<Uuid>,
    event_type: &str,
    detail: Value,
) -> Result<(), String> {
    let existing: Option<IdRow> = diesel::sql_query(
        "SELECT id FROM task_deadline_events \
         WHERE task_id = $1 AND event_type = $2 LIMIT 1",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<Text, _>(event_type)
    .get_result::<IdRow>(conn)
    .optional()
    .map_err(|error| format!("Event query error: {error}"))?;
    if existing.is_none() {
        record_event(conn, branch_id, task_id, actor_id, event_type, detail)?;
    }
    Ok(())
}

/// Suppresses every pending reminder job for a task with an auditable reason.
pub(crate) fn suppress_pending_jobs(
    conn: &mut PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
    reason: &str,
    actor_id: Option<Uuid>,
) -> Result<usize, String> {
    let now = Utc::now();
    let changed = diesel::sql_query(
        "UPDATE task_reminder_jobs \
         SET status = 'suppressed', last_error = $3, updated_at = $4, \
             lease_expires_at = NULL, claimed_by = NULL, claimed_at = NULL \
         WHERE task_id = $1 AND branch_id = $2 \
           AND (status IN ('queued','claimed','provider_accepted') \
                OR (status IN ('suppressed','acknowledged') \
                    AND $3 IN ('task_closed','task_paused','task_cancelled','task_deleted','blocked_dependency','policy_paused') \
                    AND last_error IS DISTINCT FROM $3))",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(reason)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| format!("Reminder suppress error: {error}"))?;
    if changed > 0 {
        record_event(
            conn,
            branch_id,
            task_id,
            actor_id,
            "reminders_suppressed",
            json!({"reason": reason, "jobs": changed}),
        )?;
    }
    Ok(changed)
}

/// Marks pending reminders as acknowledged by a valid owner reply. Kept
/// separate from `suppressed` so Tasks can distinguish an owner acknowledging
/// from a policy/task suppression, and so a later reconciliation never revives
/// a reminder the owner already answered.
pub(crate) fn acknowledge_pending_jobs(
    conn: &mut PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
    reason: &str,
    actor_id: Option<Uuid>,
) -> Result<usize, String> {
    let now = Utc::now();
    let changed = diesel::sql_query(
        "UPDATE task_reminder_jobs \
         SET status = 'acknowledged', last_error = $3, updated_at = $4, \
             lease_expires_at = NULL, claimed_by = NULL, claimed_at = NULL \
         WHERE task_id = $1 AND branch_id = $2 \
           AND status IN ('queued','claimed','provider_accepted')",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(reason)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| format!("Reminder acknowledge error: {error}"))?;
    if changed > 0 {
        record_event(
            conn,
            branch_id,
            task_id,
            actor_id,
            "reminders_acknowledged",
            json!({"reason": reason, "jobs": changed}),
        )?;
    }
    Ok(changed)
}

/// Suppresses pending jobs for one reminder stage with an auditable reason.
/// Used when a rejected ETA cancels its follow-up without touching the
/// original deadline reminders.
pub(crate) fn suppress_pending_stage_jobs(
    conn: &mut PgConnection,
    branch_id: Uuid,
    task_id: Uuid,
    stage: &str,
    reason: &str,
    actor_id: Option<Uuid>,
) -> Result<usize, String> {
    let now = Utc::now();
    let changed = diesel::sql_query(
        "UPDATE task_reminder_jobs \
         SET status = 'suppressed', last_error = $3, updated_at = $4, \
             lease_expires_at = NULL, claimed_by = NULL, claimed_at = NULL \
         WHERE task_id = $1 AND branch_id = $2 AND stage = $5 \
           AND status IN ('queued','claimed','provider_accepted')",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(reason)
    .bind::<Timestamptz, _>(now)
    .bind::<Text, _>(stage)
    .execute(conn)
    .map_err(|error| format!("Reminder stage suppress error: {error}"))?;
    if changed > 0 {
        record_event(
            conn,
            branch_id,
            task_id,
            actor_id,
            "reminders_suppressed",
            json!({"reason": reason, "stage": stage, "jobs": changed}),
        )?;
    }
    Ok(changed)
}

/// Reconciles durable pending jobs with the task's current deadline, owner,
/// revision, state and active policy. Safe to replay: the unique delivery key
/// makes a second reconciliation a no-op.
pub(crate) fn reconcile_task_reminders(
    conn: &mut PgConnection,
    task: &Task,
) -> Result<usize, String> {
    reconcile_task_reminders_at(conn, task, Utc::now())
}

pub(crate) fn reconcile_task_reminders_at(
    conn: &mut PgConnection,
    task: &Task,
    now: DateTime<Utc>,
) -> Result<usize, String> {
    if is_terminal_status(&task.status) {
        suppress_pending_jobs(conn, task.branch_id, task.id, "task_closed", None)?;
        return Ok(0);
    }
    if is_paused_status(&task.status) {
        suppress_pending_jobs(conn, task.branch_id, task.id, "task_paused", None)?;
        return Ok(0);
    }
    if !needs_owner_followup(&task.status) {
        suppress_pending_jobs(conn, task.branch_id, task.id, "blocked_dependency", None)?;
        record_event_once(
            conn,
            task.branch_id,
            task.id,
            None,
            "blocker_routed",
            json!({"status": task.status, "reason": "blocked_dependency"}),
        )?;
        return Ok(0);
    }
    let Some(due) = task.due_date else {
        suppress_pending_jobs(conn, task.branch_id, task.id, "deadline_cleared", None)?;
        return Ok(0);
    };
    let Some(owner) = task.assignee_id else {
        suppress_pending_jobs(conn, task.branch_id, task.id, "unassigned", None)?;
        record_event_once(
            conn,
            task.branch_id,
            task.id,
            None,
            "reminder_unassigned",
            json!({"reason": "unassigned"}),
        )?;
        return Ok(0);
    };
    let Some(policy) = load_policy_for_task(conn, task)? else {
        suppress_pending_jobs(conn, task.branch_id, task.id, "no_active_policy", None)?;
        return Ok(0);
    };
    if !policy.is_active_at(now) {
        suppress_pending_jobs(conn, task.branch_id, task.id, "policy_inactive", None)?;
        return Ok(0);
    }
    if let Some(blocker) = blocked_by_incomplete_dependency(conn, task)? {
        suppress_pending_jobs(conn, task.branch_id, task.id, "blocked_dependency", None)?;
        record_event_once(
            conn,
            task.branch_id,
            task.id,
            None,
            "blocker_routed",
            json!({"blocker_task_id": blocker, "reason": "blocked_dependency"}),
        )?;
        return Ok(0);
    }
    if !policy.permits_transfer() {
        suppress_pending_stage_jobs(
            conn,
            task.branch_id,
            task.id,
            "redistribute",
            "transfer_not_authorized",
            None,
        )?;
    }

    // Invalidate obsolete jobs for old revisions, old policies, old owners or
    // an old lead before inserting fresh ones.
    let lead = policy.escalation_lead_id;
    diesel::sql_query(
        "UPDATE task_reminder_jobs \
         SET status = 'suppressed', last_error = 'superseded', updated_at = $4, \
             lease_expires_at = NULL, claimed_by = NULL, claimed_at = NULL \
         WHERE task_id = $1 AND branch_id = $2 AND status IN ('queued','claimed','provider_accepted') \
           AND (due_revision <> $3 OR policy_id <> $5 \
                OR (stage IN ('advance','grace','followup','redistribute') AND recipient_id <> $6) \
                OR (stage = 'escalation' AND ($7::uuid IS NULL OR recipient_id <> $7::uuid)))",
    )
    .bind::<SqlUuid, _>(task.id)
    .bind::<SqlUuid, _>(task.branch_id)
    .bind::<Int4, _>(task.due_revision)
    .bind::<Timestamptz, _>(now)
    .bind::<SqlUuid, _>(policy.id)
    .bind::<SqlUuid, _>(owner)
    .bind::<Nullable<SqlUuid>, _>(lead)
    .execute(conn)
    .map_err(|error| format!("Reminder reconcile error: {error}"))?;

    if lead.is_none() {
        record_event_once(
            conn,
            task.branch_id,
            task.id,
            None,
            "escalation_exception",
            json!({"reason": "no_valid_lead", "policy_id": policy.id}),
        )?;
    }

    let plan = plan_reminder_jobs(due, Some(owner), &policy);
    let mut inserted = 0usize;
    for item in plan {
        let Some(recipient) = item.recipient else {
            continue;
        };
        inserted += diesel::sql_query(
            "INSERT INTO task_reminder_jobs \
             (branch_id, task_id, policy_id, recipient_id, due_revision, stage, \
              scheduled_for, status, attempts, max_attempts, next_attempt_at, created_at, updated_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'queued', 0, $8, $7, $9, $9) \
             ON CONFLICT (task_id, due_revision, recipient_id, policy_id, stage) \
             DO UPDATE SET status = 'queued', scheduled_for = EXCLUDED.scheduled_for, \
               next_attempt_at = EXCLUDED.scheduled_for, \
               attempts = CASE \
                 WHEN task_reminder_jobs.status = 'suppressed' \
                   OR task_reminder_jobs.scheduled_for <> EXCLUDED.scheduled_for \
                 THEN 0 ELSE task_reminder_jobs.attempts END, \
               max_attempts = EXCLUDED.max_attempts, last_error = NULL, \
               created_at = CASE WHEN task_reminder_jobs.status = 'suppressed' \
                 THEN EXCLUDED.created_at ELSE task_reminder_jobs.created_at END, \
               delivered_at = NULL, updated_at = EXCLUDED.updated_at, \
               claimed_by = NULL, claimed_at = NULL, lease_expires_at = NULL \
             WHERE (task_reminder_jobs.status = 'suppressed' \
               AND task_reminder_jobs.last_error IN \
                 ('task_closed','task_paused','blocked_dependency','no_active_policy', \
                  'policy_inactive','policy_paused','task_cancelled','owner_changed', \
                  'unassigned','deadline_cleared','transfer_not_authorized')) \
               OR (task_reminder_jobs.status = 'queued' \
                 AND (task_reminder_jobs.scheduled_for <> EXCLUDED.scheduled_for \
                   OR task_reminder_jobs.max_attempts <> EXCLUDED.max_attempts))",
        )
        .bind::<SqlUuid, _>(task.branch_id)
        .bind::<SqlUuid, _>(task.id)
        .bind::<SqlUuid, _>(policy.id)
        .bind::<SqlUuid, _>(recipient)
        .bind::<Int4, _>(task.due_revision)
        .bind::<Text, _>(item.stage.as_str())
        .bind::<Timestamptz, _>(item.scheduled_for)
        .bind::<Int4, _>(policy.max_attempts)
        .bind::<Timestamptz, _>(now)
        .execute(conn)
        .map_err(|error| format!("Reminder insert error: {error}"))?;
    }
    Ok(inserted)
}

pub(crate) fn load_task(
    conn: &mut PgConnection,
    task_id: Uuid,
    branch_id: Uuid,
) -> Result<Option<Task>, String> {
    tasks::table
        .filter(tasks::id.eq(task_id).and(tasks::branch_id.eq(branch_id)))
        .first::<Task>(conn)
        .optional()
        .map_err(|error| format!("Task query error: {error}"))
}

pub(crate) fn sync_all_active_policy_tasks(
    conn: &mut PgConnection,
    now: DateTime<Utc>,
) -> Result<usize, String> {
    // The worker reconciles the full authorized policy scope, never a
    // paginated risk-list page. Terminal/paused rows stay in the scan on
    // purpose so reconciliation can suppress jobs queued before they closed.
    let ids: Vec<IdRow> = diesel::sql_query(
        "SELECT DISTINCT t.id AS id FROM tasks t \
         JOIN task_reminder_policies p ON p.branch_id = t.branch_id AND p.status = 'active' \
          AND (p.task_id = t.id OR (p.task_id IS NULL AND p.project_id IS NOT NULL AND p.project_id = t.project_id) \
               OR (p.task_id IS NULL AND p.project_id IS NULL AND p.scope = 'branch')) \
         WHERE t.due_date IS NOT NULL ORDER BY t.id ASC",
    )
    .load::<IdRow>(conn)
    .map_err(|error| format!("Reminder scan error: {error}"))?;
    let mut reconciled = 0usize;
    for row in ids {
        let task = tasks::table
            .find(row.id)
            .first::<Task>(conn)
            .optional()
            .map_err(|error| format!("Reminder task read error: {error}"))?;
        if let Some(task) = task {
            reconcile_task_reminders_at(conn, &task, now)?;
            reconciled += 1;
        }
    }
    Ok(reconciled)
}

/// Builds the read model returned with a task's deadline detail.
pub(crate) fn deadline_detail(
    conn: &mut PgConnection,
    task: &Task,
) -> Result<Value, String> {
    #[derive(QueryableByName)]
    struct EventRow {
        #[diesel(sql_type = Text)]
        event_type: String,
        #[diesel(sql_type = Jsonb)]
        detail: Value,
        #[diesel(sql_type = Timestamptz)]
        created_at: DateTime<Utc>,
    }
    #[derive(QueryableByName)]
    struct ResponseRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        kind: String,
        #[diesel(sql_type = Nullable<Text>)]
        message: Option<String>,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        proposed_eta: Option<DateTime<Utc>>,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        blocker_task_id: Option<Uuid>,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        reminder_id: Option<Uuid>,
        #[diesel(sql_type = Text)]
        decision: String,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        decided_by: Option<Uuid>,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        decided_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = Timestamptz)]
        created_at: DateTime<Utc>,
    }
    #[derive(QueryableByName)]
    struct JobSummaryRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
        #[diesel(sql_type = SqlUuid)]
        recipient_id: Uuid,
        #[diesel(sql_type = Text)]
        stage: String,
        #[diesel(sql_type = Text)]
        status: String,
        #[diesel(sql_type = Timestamptz)]
        scheduled_for: DateTime<Utc>,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        delivered_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        next_attempt_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = Int4)]
        attempts: i32,
        #[diesel(sql_type = Int4)]
        max_attempts: i32,
        #[diesel(sql_type = Nullable<Text>)]
        last_error: Option<String>,
    }
    #[derive(QueryableByName)]
    struct StatusCountRow {
        #[diesel(sql_type = Text)]
        status: String,
        #[diesel(sql_type = BigInt)]
        n: i64,
    }
    #[derive(QueryableByName)]
    struct PolicySummaryRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        status: String,
        #[diesel(sql_type = Text)]
        mode: String,
        #[diesel(sql_type = Int4)]
        advance_minutes: i32,
        #[diesel(sql_type = Int4)]
        grace_minutes: i32,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        escalation_lead_id: Option<Uuid>,
        #[diesel(sql_type = Text)]
        timezone: String,
        #[diesel(sql_type = Int4)]
        unanswered_business_minutes: i32,
        #[diesel(sql_type = Timestamptz)]
        updated_at: DateTime<Utc>,
    }
    #[derive(QueryableByName)]
    struct BlockerRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        title: String,
        #[diesel(sql_type = Text)]
        status: String,
        #[diesel(sql_type = Nullable<SqlUuid>)]
        assignee_id: Option<Uuid>,
    }
    #[derive(QueryableByName)]
    struct NextJobRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
        #[diesel(sql_type = Text)]
        stage: String,
        #[diesel(sql_type = Text)]
        status: String,
        #[diesel(sql_type = Timestamptz)]
        scheduled_for: DateTime<Utc>,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        next_attempt_at: Option<DateTime<Utc>>,
        #[diesel(sql_type = SqlUuid)]
        recipient_id: Uuid,
    }

    let events: Vec<EventRow> = diesel::sql_query(
        "SELECT event_type, detail, created_at FROM task_deadline_events \
         WHERE task_id = $1 ORDER BY created_at DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(task.id)
    .load(conn)
    .map_err(|error| format!("Deadline events error: {error}"))?;
    let responses: Vec<ResponseRow> = diesel::sql_query(
        "SELECT id, kind, message, proposed_eta, blocker_task_id, reminder_id, \
                decision, decided_by, decided_at, created_at \
         FROM task_deadline_responses WHERE task_id = $1 \
         ORDER BY created_at DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(task.id)
    .load(conn)
    .map_err(|error| format!("Deadline responses error: {error}"))?;
    let jobs: Vec<JobSummaryRow> = diesel::sql_query(
        "SELECT id, recipient_id, stage, status, scheduled_for, delivered_at, \
                next_attempt_at, attempts, max_attempts, last_error \
         FROM task_reminder_jobs WHERE task_id = $1 \
         ORDER BY scheduled_for DESC LIMIT 30",
    )
    .bind::<SqlUuid, _>(task.id)
    .load(conn)
    .map_err(|error| format!("Deadline jobs error: {error}"))?;
    let status_rows: Vec<StatusCountRow> = diesel::sql_query(
        "SELECT status, count(*)::bigint AS n FROM task_reminder_jobs \
         WHERE task_id = $1 GROUP BY status",
    )
    .bind::<SqlUuid, _>(task.id)
    .load(conn)
    .map_err(|error| format!("Deadline job states error: {error}"))?;
    let mut reminder_states = serde_json::Map::new();
    for state in [
        "queued",
        "provider_accepted",
        "delivered",
        "failed",
        "suppressed",
        "acknowledged",
    ] {
        reminder_states.insert(state.to_string(), json!(0));
    }
    for row in status_rows {
        reminder_states.insert(row.status, json!(row.n));
    }
    let policies: Vec<PolicySummaryRow> = diesel::sql_query(
        "SELECT id, status, mode, advance_minutes, grace_minutes, escalation_lead_id, \
                timezone, unanswered_business_minutes, updated_at \
         FROM task_reminder_policies WHERE task_id = $1 ORDER BY created_at DESC",
    )
    .bind::<SqlUuid, _>(task.id)
    .load(conn)
    .map_err(|error| format!("Deadline policies error: {error}"))?;
    let now = Utc::now();
    let active_policy = load_policy_for_task(conn, task)?;
    let next_action = match (task.due_date, task.assignee_id, active_policy.as_ref()) {
        (Some(due), Some(_), Some(policy)) if policy.is_active_at(now) => {
            describe_next_action(due, task.assignee_id, policy, now)
        }
        _ => Value::Null,
    };
    let next_job_row = diesel::sql_query(
        "SELECT id, stage, status, scheduled_for, next_attempt_at, recipient_id \
         FROM task_reminder_jobs \
         WHERE task_id = $1 AND status IN ('queued','claimed','provider_accepted') \
         ORDER BY scheduled_for ASC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(task.id)
    .get_result::<NextJobRow>(conn)
    .optional()
    .map_err(|error| format!("Next action query error: {error}"))?;
    let latest_owner_reminder: Option<Uuid> = match task.assignee_id {
        Some(owner) => diesel::sql_query(
            "SELECT id FROM task_reminder_jobs \
             WHERE task_id = $1 AND recipient_id = $2 AND due_revision = $3 \
               AND status IN ('queued','claimed','provider_accepted','delivered','acknowledged') \
             ORDER BY delivered_at DESC NULLS LAST, created_at DESC LIMIT 1",
        )
        .bind::<SqlUuid, _>(task.id)
        .bind::<SqlUuid, _>(owner)
        .bind::<Int4, _>(task.due_revision)
        .get_result::<IdRow>(conn)
        .optional()
        .map_err(|error| format!("Owner reminder query error: {error}"))?
        .map(|row| row.id),
        None => None,
    };
    // `tasks.dependencies` is the canonical, replaceable dependency set. A
    // blocker response is an audit record and must not re-add an edge after a
    // user clears it through PUT /blocked-by. Keeping the read model derived
    // from the task row also makes the response, scheduler and dependency
    // editor agree about whether follow-up is currently blocked.
    let dependency_ids = dependency_ids_for_deadline(task.dependencies.as_deref());
    let mut blockers = Vec::new();
    for dependency_id in dependency_ids {
        let row = diesel::sql_query(
            "SELECT id, title, status, assignee_id FROM tasks \
             WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(dependency_id)
        .bind::<SqlUuid, _>(task.branch_id)
        .get_result::<BlockerRow>(conn)
        .optional()
        .map_err(|error| format!("Blocker task query error: {error}"))?;
        if let Some(row) = row {
            blockers.push(json!({
                "id": row.id,
                "title": row.title,
                "status": row.status,
                "assignee_id": row.assignee_id,
                "incomplete": !is_terminal_status(&row.status),
            }));
        }
    }
    let blocker_owner = blockers
        .iter()
        .filter(|row| row.get("incomplete").and_then(Value::as_bool) == Some(true))
        .find_map(|row| row.get("assignee_id").and_then(Value::as_str))
        .and_then(|raw| Uuid::parse_str(raw).ok());
    let active_policy_summary = policies
        .iter()
        .find(|row| row.status == "active")
        .or_else(|| policies.first());
    let (next_job, expected_actor) = match next_job_row {
        Some(row) => {
            let role = if row.stage == "escalation" {
                "lead"
            } else if blocker_owner == Some(row.recipient_id) {
                "blocker_owner"
            } else if task.assignee_id == Some(row.recipient_id) {
                "owner"
            } else if active_policy_summary.and_then(|policy| policy.escalation_lead_id)
                == Some(row.recipient_id)
            {
                "lead"
            } else {
                "reviewer"
            };
            (
                json!({
                    "id": row.id,
                    "stage": row.stage,
                    "status": row.status,
                    "scheduled_for": row.scheduled_for,
                    "next_attempt_at": row.next_attempt_at,
                    "recipient_id": row.recipient_id,
                }),
                json!({"id": row.recipient_id, "role": role}),
            )
        }
        None => {
            let actor = if let Some(blocker_owner) = blocker_owner {
                Some((blocker_owner, "blocker_owner"))
            } else if let Some(owner) = task.assignee_id {
                Some((owner, "owner"))
            } else {
                active_policy_summary
                    .and_then(|policy| policy.escalation_lead_id)
                    .map(|lead| (lead, "lead"))
            };
            (
                Value::Null,
                actor.map_or(
                    json!({"id": Value::Null, "role": "unassigned"}),
                    |(id, role)| json!({"id": id, "role": role}),
                ),
            )
        }
    };
    let exceptions: Vec<Value> = events
        .iter()
        .filter(|row| row.event_type.ends_with("_exception"))
        .map(|row| json!({
            "event_type": row.event_type,
            "detail": row.detail,
            "created_at": row.created_at,
        }))
        .collect();

    Ok(json!({
        "due_all_day": task.due_all_day,
        "due_timezone": task.due_timezone,
        "due_date_only": task.due_date_only,
        "due_revision": task.due_revision,
        "original_due_date": task.original_due_date.or(task.due_date),
        "current_due_date": task.due_date,
        "latest_owner_reminder_id": latest_owner_reminder,
        "next_action": next_action,
        "next_job": next_job,
        "expected_actor": expected_actor,
        "blockers": blockers,
        "exceptions": exceptions,
        "latest_response": responses.first().map(|row| json!({
            "id": row.id,
            "kind": row.kind,
            "message": row.message,
            "proposed_eta": row.proposed_eta,
            "blocker_task_id": row.blocker_task_id,
            "reminder_id": row.reminder_id,
            "decision": row.decision,
            "decided_by": row.decided_by,
            "decided_at": row.decided_at,
            "created_at": row.created_at,
        })),
        "responses": responses.iter().map(|row| json!({
            "id": row.id,
            "kind": row.kind,
            "message": row.message,
            "proposed_eta": row.proposed_eta,
            "blocker_task_id": row.blocker_task_id,
            "reminder_id": row.reminder_id,
            "decision": row.decision,
            "decided_by": row.decided_by,
            "decided_at": row.decided_at,
            "created_at": row.created_at,
        })).collect::<Vec<_>>(),
        "reminder_states": Value::Object(reminder_states),
        "reminders": jobs.iter().map(|row| json!({
            "id": row.id,
            "recipient_id": row.recipient_id,
            "stage": row.stage,
            "status": row.status,
            "scheduled_for": row.scheduled_for,
            "delivered_at": row.delivered_at,
            "next_attempt_at": row.next_attempt_at,
            "attempts": row.attempts,
            "max_attempts": row.max_attempts,
            "last_error": row.last_error,
        })).collect::<Vec<_>>(),
        "policies": policies.iter().map(|row| json!({
            "id": row.id,
            "status": row.status,
            "mode": row.mode,
            "advance_minutes": row.advance_minutes,
            "grace_minutes": row.grace_minutes,
            "escalation_lead_id": row.escalation_lead_id,
            "timezone": row.timezone,
            "unanswered_business_minutes": row.unanswered_business_minutes,
            "updated_at": row.updated_at,
        })).collect::<Vec<_>>(),
        "events": events.iter().map(|row| json!({
            "event_type": row.event_type,
            "detail": row.detail,
            "created_at": row.created_at,
        })).collect::<Vec<_>>(),
    }))
}

/// Validates and normalizes the core policy fields shared by preview and save.
pub(crate) fn validate_policy_fields(policy: &ReminderPolicy) -> Result<(), String> {
    parse_timezone(&policy.timezone).map_err(|_| "Unknown time zone".to_string())?;
    if !(0..=10080).contains(&policy.advance_minutes) {
        return Err("advance_minutes must be between 0 and 10080".to_string());
    }
    if !(0..=10080).contains(&policy.grace_minutes) {
        return Err("grace_minutes must be between 0 and 10080".to_string());
    }
    if !(1..=10).contains(&policy.max_attempts) {
        return Err("max_attempts must be between 1 and 10".to_string());
    }
    if !(0..=86400).contains(&policy.retry_backoff_seconds) {
        return Err("retry_backoff_seconds must be between 0 and 86400".to_string());
    }
    if policy.workday_start_minute < 0 || policy.workday_start_minute > 1439
        || policy.workday_end_minute < 0 || policy.workday_end_minute > 1440
    {
        return Err("workday minutes are out of range".to_string());
    }
    if policy.unanswered_business_minutes < 0 || policy.unanswered_business_minutes > 100000 {
        return Err("unanswered_business_minutes is out of range".to_string());
    }
    if !matches!(
        policy.mode.as_str(),
        "follow_up_only" | "approval_required_transfer" | "delegated_transfer"
    ) {
        return Err("Unknown reminder mode".to_string());
    }
    Ok(())
}

/// Pure helper used by preview to describe the next scheduled action.
pub(crate) fn describe_next_action(
    due: DateTime<Utc>,
    owner: Option<Uuid>,
    policy: &ReminderPolicy,
    now: DateTime<Utc>,
) -> Value {
    let items = plan_reminder_jobs(due, owner, policy);
    let next = items
        .iter()
        .filter(|item| item.scheduled_for >= now)
        .min_by_key(|item| item.scheduled_for)
        .or_else(|| items.last());
    let escalation_due = add_business_minutes(
        due + chrono::Duration::minutes(policy.grace_minutes.max(0)),
        policy.unanswered_business_minutes.max(0),
        policy,
    );
    json!({
        "next_stage": next.map(|item| item.stage.as_str()),
        "next_at": next.map(|item| item.scheduled_for),
        "stages": items.iter().map(|item| json!({
            "stage": item.stage.as_str(),
            "scheduled_for": item.scheduled_for,
            "recipient_id": item.recipient,
        })).collect::<Vec<_>>(),
        "escalation_at": escalation_due,
        "requires_approval": !policy.permits_transfer(),
    })
}

/// Assembles a `ReminderPolicy` draft from an existing policy or defaults.
pub(crate) fn policy_draft(
    task_branch_id: Uuid,
    task_id: Option<Uuid>,
    project_id: Option<Uuid>,
    existing: Option<ReminderPolicy>,
) -> ReminderPolicy {
    if let Some(policy) = existing {
        return policy;
    }
    ReminderPolicy {
        id: Uuid::new_v4(),
        branch_id: task_branch_id,
        task_id,
        project_id,
        scope: if task_id.is_some() { "task" } else if project_id.is_some() { "project" } else { "branch" }.to_string(),
        status: "active".to_string(),
        mode: "follow_up_only".to_string(),
        advance_minutes: 60,
        grace_minutes: 30,
        max_attempts: 3,
        retry_backoff_seconds: 300,
        timezone: "UTC".to_string(),
        workday_start_minute: 540,
        workday_end_minute: 1020,
        weekend_days: vec![0, 6],
        holidays: Vec::new(),
        escalation_lead_id: None,
        unanswered_business_minutes: 480,
        pause_at: None,
        expires_at: None,
        approved_by: None,
    }
}

/// Reconciles a task loaded from storage on the shared scheduler pool.
pub(crate) fn reconcile_task_by_id(
    state: &TasksState,
    task_id: Uuid,
    branch_id: Uuid,
) -> Result<(), String> {
    let mut conn = state.pool.get().map_err(|error| format!("Pool error: {error}"))?;
    if let Some(task) = load_task(&mut conn, task_id, branch_id)? {
        reconcile_task_reminders(&mut conn, &task)?;
    }
    Ok(())
}

/// True when a task has an incomplete prerequisite in the same branch.
pub(crate) fn blocked_by_incomplete_dependency(
    conn: &mut PgConnection,
    task: &Task,
) -> Result<Option<Uuid>, String> {
    let deps: Vec<Option<Uuid>> = task.dependencies.clone().unwrap_or_default();
    let ids: Vec<Uuid> = deps.into_iter().flatten().collect();
    for dependency_id in ids {
        let dep = tasks::table
            .filter(tasks::id.eq(dependency_id).and(tasks::branch_id.eq(task.branch_id)))
            .select((tasks::id, tasks::status))
            .first::<(Uuid, String)>(conn)
            .optional()
            .map_err(|error| format!("Dependency query error: {error}"))?;
        if let Some((id, status)) = dep {
            if !is_terminal_status(&status) {
                return Ok(Some(id));
            }
        }
    }
    Ok(None)
}

/// Return the currently configured prerequisite IDs for the deadline read
/// model. Responses are intentionally not an input: they describe how an
/// edge was reported, while the task's dependency column describes whether it
/// still exists after a replacement/clear operation.
pub(crate) fn dependency_ids_for_deadline(
    dependencies: Option<&[Option<Uuid>]>,
) -> Vec<Uuid> {
    dependencies
        .unwrap_or_default()
        .iter()
        .flatten()
        .copied()
        .collect()
}

#[cfg(test)]
mod dependency_tests {
    use super::dependency_ids_for_deadline;
    use uuid::Uuid;

    #[test]
    fn cleared_dependencies_do_not_reappear_from_a_prior_blocker_response() {
        let blocker = Uuid::new_v4();
        let configured = Some(vec![Some(blocker)]);
        assert_eq!(dependency_ids_for_deadline(configured.as_deref()), vec![blocker]);

        let cleared: Option<Vec<Option<Uuid>>> = Some(Vec::new());
        assert!(dependency_ids_for_deadline(cleared.as_deref()).is_empty());
        assert!(dependency_ids_for_deadline(None).is_empty());
    }
}

/// Whether a task has a closed/open state that must never be mutated by a
/// late reply or stale transfer.
pub(crate) fn task_is_closed(task: &Task) -> bool {
    is_terminal_status(&task.status)
}

pub(crate) fn stage_requires_owner(stage: &str) -> bool {
    matches!(
        ReminderStage::parse(stage),
        Some(ReminderStage::Advance)
            | Some(ReminderStage::Grace)
            | Some(ReminderStage::Followup)
            | Some(ReminderStage::Redistribute)
    )
}

pub(crate) fn stored_deadline(task: &Task) -> ResolvedDeadline {
    ResolvedDeadline::from_stored(
        task.due_date,
        task.due_all_day,
        task.due_timezone.clone(),
        task.due_date_only,
    )
}
