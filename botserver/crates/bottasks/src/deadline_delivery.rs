//! Durable reminder delivery worker (#4305) and reply/blocker/ETA escalation
//! checks (#4304). Every stage uses the unique job key for duplicate
//! suppression and a claim/lease for safe multi-worker execution.

use chrono::{DateTime, Duration, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Int4, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::deadline::{
    add_business_minutes, display_date, parse_timezone, ReminderPolicy, ReminderStage,
};
use crate::deadline_store::{
    blocked_by_incomplete_dependency, load_policy_by_id, load_task, record_event,
    reconcile_task_reminders, ReminderJobRow,
};
use crate::state::TasksState;
use crate::task_api::assignee;
use crate::task_api::deadline_rules::{
    is_paused_status, needs_owner_followup, DUE_SOON_DUE_SQL, OVERDUE_DUE_SQL,
    RISK_EXCLUDED_STATUS_SQL,
};
use crate::task_api::redistribution::{
    preview_redistribution, BackupCandidate, TaskContext,
};
use crate::types::Task;

const REMINDER_KIND: &str = "task_reminder";
const REMINDER_RESOURCE_TYPE: &str = "task_reminder";

#[derive(QueryableByName)]
struct ClaimedJobRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    task_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    policy_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    recipient_id: Uuid,
    #[diesel(sql_type = Int4)]
    due_revision: i32,
    #[diesel(sql_type = Text)]
    stage: String,
    #[diesel(sql_type = Timestamptz)]
    scheduled_for: DateTime<Utc>,
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Int4)]
    attempts: i32,
    #[diesel(sql_type = Int4)]
    max_attempts: i32,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

impl ClaimedJobRow {
    fn into_job(self) -> ReminderJobRow {
        ReminderJobRow {
            id: self.id,
            branch_id: self.branch_id,
            task_id: self.task_id,
            policy_id: self.policy_id,
            recipient_id: self.recipient_id,
            due_revision: self.due_revision,
            stage: self.stage.clone(),
            scheduled_for: self.scheduled_for,
            status: self.status.clone(),
            attempts: self.attempts,
            max_attempts: self.max_attempts,
            next_attempt_at: self.scheduled_for,
            claimed_by: Some("worker".to_string()),
            claimed_at: None,
            lease_expires_at: None,
            delivered_at: None,
            last_error: None,
            created_at: self.created_at,
            updated_at: self.created_at,
        }
    }
}

#[derive(QueryableByName)]
struct BoolRow {
    #[diesel(sql_type = Bool)]
    found: bool,
}

#[derive(QueryableByName)]
struct StageJobRow {
    #[diesel(sql_type = Text)]
    status: String,
    #[diesel(sql_type = Nullable<Timestamptz>)]
    delivered_at: Option<DateTime<Utc>>,
}

#[derive(QueryableByName)]
struct CandidateRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Bool)]
    is_active: bool,
    #[diesel(sql_type = Bool)]
    same_branch: bool,
    #[diesel(sql_type = Nullable<diesel::sql_types::Float8>)]
    committed_hours: Option<f64>,
}

pub(crate) fn locale_for_user(conn: &mut PgConnection, user_id: Uuid) -> botlib::i18n::Locale {
    #[derive(QueryableByName)]
    struct PrefRow {
        #[diesel(sql_type = Nullable<Text>)]
        value: Option<String>,
    }
    let row = diesel::sql_query(
        "SELECT preference_value::text AS value FROM user_preferences \
         WHERE user_id = $1 AND preference_key = 'locale' LIMIT 1",
    )
    .bind::<SqlUuid, _>(user_id)
    .get_result::<PrefRow>(conn)
    .optional()
    .ok()
    .flatten();
    row.and_then(|row| row.value)
        .and_then(|raw| serde_json::from_str::<String>(&raw).ok())
        .and_then(|code| botlib::i18n::Locale::new(code.trim()))
        .unwrap_or_default()
}

fn due_label(task: &Task) -> String {
    if task.due_all_day {
        if let Some(date) = display_date(
            task.due_date,
            task.due_all_day,
            task.due_timezone.as_deref(),
            task.due_date_only,
        ) {
            return format!("{} {}", date.format("%Y-%m-%d"), task.due_timezone.as_deref().unwrap_or("UTC"));
        }
    }
    match task.due_date {
        Some(instant) => {
            let zone = task
                .due_timezone
                .as_deref()
                .and_then(|raw| parse_timezone(raw).ok())
                .unwrap_or(chrono_tz::Tz::UTC);
            format!(
                "{} {}",
                instant.with_timezone(&zone).format("%Y-%m-%d %H:%M"),
                task.due_timezone.as_deref().unwrap_or("UTC")
            )
        }
        None => String::new(),
    }
}

pub(crate) fn delivery_key(job: &ReminderJobRow) -> String {
    format!(
        "task:{}:r{}:{}:{}:{}",
        job.task_id, job.due_revision, job.recipient_id, job.policy_id, job.stage
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetryDecision {
    Retry { next_attempt_at: DateTime<Utc> },
    Fail,
}

/// Pure retry/backoff decision shared by the durable worker and the offline
/// fake-clock regression fixture.
pub(crate) fn retry_decision(
    policy: &ReminderPolicy,
    attempts: i32,
    permanent: bool,
    now: DateTime<Utc>,
) -> RetryDecision {
    let max_attempts = policy.max_attempts.max(1);
    if !permanent && attempts < max_attempts {
        let shift = u32::try_from((attempts - 1).max(0)).unwrap_or(0).min(10);
        let base = policy.retry_backoff_seconds.max(1);
        let backoff = base.saturating_mul(1i64 << shift).clamp(1, 86_400);
        RetryDecision::Retry {
            next_attempt_at: now + Duration::seconds(backoff),
        }
    } else {
        RetryDecision::Fail
    }
}

fn body_key(stage: &str) -> &'static str {
    match ReminderStage::parse(stage) {
        Some(ReminderStage::Advance) => "tasks-reminder-advance-body",
        Some(ReminderStage::Grace) => "tasks-reminder-grace-body",
        Some(ReminderStage::Followup) => "tasks-reminder-followup-body",
        Some(ReminderStage::Escalation) => "tasks-reminder-escalation-body",
        _ => "tasks-reminder-exception-body",
    }
}

fn response_kind_key(kind: Option<&str>) -> &'static str {
    match kind.unwrap_or("none") {
        "acknowledge" => "tasks-response-kind-acknowledge",
        "eta" => "tasks-response-kind-eta",
        "blocker" => "tasks-response-kind-blocker",
        "request_help" => "tasks-response-kind-request-help",
        "complete" => "tasks-response-kind-complete",
        _ => "tasks-response-kind-none",
    }
}

/// Pure localized escalation evidence, impact and review options shared by
/// the durable worker and the offline reply/escalation timeline fixture.
pub(crate) fn render_escalation_sections(
    locale: &botlib::i18n::Locale,
    response_kind: Option<&str>,
    delivered_at: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    status: &str,
    due: &str,
    timezone: &str,
    blocker_label: &str,
) -> (String, String, String) {
    let response_label = botlib::i18n::translate(
        locale,
        response_kind_key(response_kind),
        &[],
    );
    let delivered_label = delivered_at.unwrap_or(now).format("%Y-%m-%d %H:%M UTC").to_string();
    let evidence = botlib::i18n::translate(
        locale,
        "tasks-reminder-escalation-evidence",
        &[
            ("response", response_label.as_str()),
            ("delivered", delivered_label.as_str()),
        ],
    );
    let impact = botlib::i18n::translate(
        locale,
        "tasks-reminder-escalation-impact",
        &[
            ("status", status),
            ("due", due),
            ("timezone", timezone),
            ("blocker", blocker_label),
        ],
    );
    let options = botlib::i18n::translate(locale, "tasks-reminder-escalation-options", &[]);
    (evidence, impact, options)
}

/// Pure localized reminder copy. Production resolves the recipient locale
/// and escalation facts from storage, then routes the draft through
/// `NotificationSink`; the offline timeline fixture calls the same renderer
/// with a captured sink and never touches a production recipient.
pub(crate) fn render_reminder_notification(
    locale: &botlib::i18n::Locale,
    task_title: &str,
    due: &str,
    timezone: &str,
    stage: &str,
    escalation: Option<(&str, &str, &str)>,
) -> (String, String) {
    let title = botlib::i18n::translate(locale, "tasks-reminder-title", &[]);
    let body = botlib::i18n::translate(
        locale,
        body_key(stage),
        &[
            ("task", task_title),
            ("due", due),
            ("timezone", timezone),
        ],
    );
    if stage != "escalation" {
        return (title, body);
    }
    match escalation {
        Some((evidence, impact, options)) => (
            title,
            format!("{body}\n{evidence}\n{impact}\n{options}"),
        ),
        None => (title, body),
    }
}

fn escalation_evidence(
    conn: &mut PgConnection,
    task: &Task,
    locale: &botlib::i18n::Locale,
    now: DateTime<Utc>,
) -> (String, String, String, String) {
    #[derive(QueryableByName)]
    struct ResponseKindRow {
        #[diesel(sql_type = Text)]
        kind: String,
    }
    #[derive(QueryableByName)]
    struct DeliveredRow {
        #[diesel(sql_type = Nullable<Timestamptz>)]
        delivered_at: Option<DateTime<Utc>>,
    }
    #[derive(QueryableByName)]
    struct TaskTitleRow {
        #[diesel(sql_type = Text)]
        title: String,
    }
    let latest_kind: Option<String> = diesel::sql_query(
        "SELECT kind FROM task_deadline_responses \
         WHERE task_id = $1 ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(task.id)
    .get_result::<ResponseKindRow>(conn)
    .optional()
    .ok()
    .flatten()
    .map(|row| row.kind);
    let delivered_at: Option<DateTime<Utc>> = diesel::sql_query(
        "SELECT delivered_at FROM task_reminder_jobs \
         WHERE task_id = $1 AND stage = 'grace' \
         ORDER BY delivered_at DESC NULLS LAST LIMIT 1",
    )
    .bind::<SqlUuid, _>(task.id)
    .get_result::<DeliveredRow>(conn)
    .optional()
    .ok()
    .flatten()
    .and_then(|row| row.delivered_at);
    let blocker_id = blocked_by_incomplete_dependency(conn, task).ok().flatten();
    let blocker_label = match blocker_id {
        Some(blocker) => diesel::sql_query(
            "SELECT title FROM tasks WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(blocker)
        .bind::<SqlUuid, _>(task.branch_id)
        .get_result::<TaskTitleRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| row.title)
        .unwrap_or_else(|| blocker.to_string()),
        None => botlib::i18n::translate(locale, "tasks-reminder-none", &[]),
    };
    let due = due_label(task);
    let timezone = task.due_timezone.as_deref().unwrap_or("UTC");
    let (evidence, impact, options) = render_escalation_sections(
        locale,
        latest_kind.as_deref(),
        delivered_at,
        now,
        task.status.as_str(),
        due.as_str(),
        timezone,
        blocker_label.as_str(),
    );
    let title = botlib::i18n::translate(locale, "tasks-reminder-title", &[]);
    (title, evidence, impact, options)
}

fn notification_content(
    conn: &mut PgConnection,
    recipient: Uuid,
    task: &Task,
    stage: &str,
    now: DateTime<Utc>,
) -> (String, String) {
    let locale = locale_for_user(conn, recipient);
    let due = due_label(task);
    let timezone = task.due_timezone.as_deref().unwrap_or("UTC");
    if stage != "escalation" {
        return render_reminder_notification(
            &locale,
            &task.title,
            due.as_str(),
            timezone,
            stage,
            None,
        );
    }
    let (_, evidence, impact, options) = escalation_evidence(conn, task, &locale, now);
    render_reminder_notification(
        &locale,
        &task.title,
        due.as_str(),
        timezone,
        stage,
        Some((evidence.as_str(), impact.as_str(), options.as_str())),
    )
}

fn recipient_valid(conn: &mut PgConnection, branch_id: Uuid, recipient: Uuid) -> bool {
    assignee::resolve_assignee(conn, branch_id, recipient).is_ok()
}

fn recipient_accepts_reminders(conn: &mut PgConnection, recipient: Uuid) -> bool {
    #[derive(QueryableByName)]
    struct PrefRow {
        #[diesel(sql_type = Nullable<Text>)]
        value: Option<String>,
    }
    let value = diesel::sql_query(
        "SELECT COALESCE(preference_value->>'task_reminders', \
                preference_value->>'reminders') AS value \
         FROM user_preferences \
         WHERE user_id = $1 AND preference_key = 'notifications' LIMIT 1",
    )
    .bind::<SqlUuid, _>(recipient)
    .get_result::<PrefRow>(conn)
    .optional()
    .ok()
    .flatten()
    .and_then(|row| row.value);
    match value {
        Some(raw) => !matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "false" | "0" | "off" | "no"
        ),
        None => true,
    }
}

fn send_exception_notice(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    task: &Task,
    policy: &ReminderPolicy,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<bool, String> {
    let Some(lead) = policy.escalation_lead_id else {
        return Ok(false);
    };
    if lead == job.recipient_id {
        return Ok(false);
    }
    if !recipient_valid(conn, job.branch_id, lead)
        || !recipient_accepts_reminders(conn, lead)
    {
        return Ok(false);
    }
    let locale = locale_for_user(conn, lead);
    let title = botlib::i18n::translate(&locale, "tasks-reminder-title", &[]);
    let due = due_label(task);
    let timezone = task.due_timezone.as_deref().unwrap_or("UTC");
    let body = botlib::i18n::translate(
        &locale,
        "tasks-reminder-exception-body",
        &[
            ("task", task.title.as_str()),
            ("due", due.as_str()),
            ("timezone", timezone),
        ],
    );
    let key = format!("{}:exception:{}", delivery_key(job), reason);
    let params = json!({"id": task.id.to_string(), "task_id": task.id.to_string()}).to_string();
    let inserted = diesel::sql_query(
        "INSERT INTO user_notifications \
         (user_id, org_id, kind, resource_type, resource_id, title, body, \
          deep_app, deep_params, actor_id) \
         VALUES ($1, NULL, 'task_reminder_exception', 'task_reminder_exception', $2, $3, $4, 'tasks', $5::jsonb, NULL) \
         ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(lead)
    .bind::<Text, _>(&key)
    .bind::<Text, _>(&title)
    .bind::<Text, _>(&body)
    .bind::<Text, _>(&params)
    .execute(conn)
    .map_err(|error| format!("Exception notification error: {error}"))?;
    if inserted > 0 {
        record_event(
            conn,
            job.branch_id,
            task.id,
            None,
            "reminder_exception_routed",
            json!({
                "stage": job.stage,
                "reason": reason,
                "lead_id": lead,
                "at": now,
            }),
        )?;
    }
    Ok(inserted > 0)
}

fn set_job_status(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    status: &str,
    reason: Option<&str>,
    now: DateTime<Utc>,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE task_reminder_jobs SET status = $2, last_error = $3, updated_at = $4, \
           claimed_by = NULL, claimed_at = NULL, lease_expires_at = NULL \
         WHERE id = $1",
    )
    .bind::<SqlUuid, _>(job.id)
    .bind::<Text, _>(status)
    .bind::<Nullable<Text>, _>(reason)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| format!("Reminder status error: {error}"))?;
    Ok(())
}

fn mark_delivered(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    now: DateTime<Utc>,
    duplicate: bool,
) -> Result<(), String> {
    diesel::sql_query(
        "UPDATE task_reminder_jobs SET status = 'delivered', delivered_at = $2, \
           last_error = NULL, updated_at = $2, next_attempt_at = $2, \
           claimed_by = NULL, claimed_at = NULL, lease_expires_at = NULL \
         WHERE id = $1",
    )
    .bind::<SqlUuid, _>(job.id)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| format!("Reminder delivered error: {error}"))?;
    record_event(
        conn,
        job.branch_id,
        job.task_id,
        None,
        if duplicate {
            "reminder_duplicate_suppressed"
        } else {
            "reminder_delivered"
        },
        json!({"stage": job.stage, "recipient_id": job.recipient_id}),
    )
}

fn suppress_job(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    set_job_status(conn, job, "suppressed", Some(reason), now)?;
    record_event(
        conn,
        job.branch_id,
        job.task_id,
        None,
        "reminder_suppressed",
        json!({"stage": job.stage, "reason": reason, "recipient_id": job.recipient_id}),
    )
}

fn retry_or_fail(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    policy: &ReminderPolicy,
    error: &str,
    permanent: bool,
    now: DateTime<Utc>,
) -> Result<(), String> {
    match retry_decision(policy, job.attempts, permanent, now) {
        RetryDecision::Retry { next_attempt_at: next } => {
            diesel::sql_query(
                "UPDATE task_reminder_jobs SET status = 'queued', next_attempt_at = $2, \
                   last_error = $3, updated_at = $4, claimed_by = NULL, claimed_at = NULL, \
                   lease_expires_at = NULL WHERE id = $1",
            )
            .bind::<SqlUuid, _>(job.id)
            .bind::<Timestamptz, _>(next)
            .bind::<Text, _>(error)
            .bind::<Timestamptz, _>(now)
            .execute(conn)
            .map_err(|db| format!("Reminder retry error: {db}"))?;
            record_event(
                conn,
                job.branch_id,
                job.task_id,
                None,
                "delivery_failed",
                json!({
                    "stage": job.stage,
                    "attempt": job.attempts,
                    "retry_at": next,
                    "error": error,
                    "permanent": false,
                }),
            )?;
            Ok(())
        }
        RetryDecision::Fail => {
            set_job_status(conn, job, "failed", Some(error), now)?;
            record_event(
                conn,
                job.branch_id,
                job.task_id,
                None,
                "delivery_failed",
                json!({
                    "stage": job.stage,
                    "attempt": job.attempts,
                    "error": error,
                    "permanent": true,
                }),
            )
        }
    }
}

fn latest_response_after(
    conn: &mut PgConnection,
    task_id: Uuid,
    after: DateTime<Utc>,
) -> Result<bool, String> {
    response_since(conn, task_id, after, false)
}

fn response_since(
    conn: &mut PgConnection,
    task_id: Uuid,
    after: DateTime<Utc>,
    include_boundary: bool,
) -> Result<bool, String> {
    let row = diesel::sql_query(
        "SELECT EXISTS (SELECT 1 FROM task_deadline_responses \
         WHERE task_id = $1 AND (created_at > $2 OR ($3 AND created_at = $2))) AS found",
    )
    .bind::<SqlUuid, _>(task_id)
    .bind::<Timestamptz, _>(after)
    .bind::<diesel::sql_types::Bool, _>(include_boundary)
    .get_result::<BoolRow>(conn)
    .map_err(|error| format!("Response query error: {error}"))?;
    Ok(row.found)
}

/// One localized notification ready to be routed to a recipient. Production
/// inserts it into `user_notifications`; offline tests capture it in memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotificationDraft {
    pub recipient: Uuid,
    pub kind: &'static str,
    pub resource_type: &'static str,
    pub resource_id: String,
    pub title: String,
    pub body: String,
    pub deep_app: &'static str,
    pub deep_params: String,
}

/// Injectable notification boundary. `UserNotificationSink` is the only
/// production implementation; tests substitute a captured in-memory sink.
pub(crate) trait NotificationSink {
    /// Returns `true` when this call created the visible notice and `false`
    /// when the unique delivery key already existed.
    fn deliver(&mut self, notice: &NotificationDraft) -> Result<bool, String>;
}

pub(crate) struct UserNotificationSink<'a> {
    pub(crate) conn: &'a mut PgConnection,
}

impl NotificationSink for UserNotificationSink<'_> {
    fn deliver(&mut self, notice: &NotificationDraft) -> Result<bool, String> {
        let inserted = diesel::sql_query(
            "INSERT INTO user_notifications \
             (user_id, org_id, kind, resource_type, resource_id, title, body, \
              deep_app, deep_params, actor_id) \
             VALUES ($1, NULL, $2, $3, $4, $5, $6, $7, $8::jsonb, NULL) \
             ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(notice.recipient)
        .bind::<Text, _>(notice.kind)
        .bind::<Text, _>(notice.resource_type)
        .bind::<Text, _>(&notice.resource_id)
        .bind::<Text, _>(&notice.title)
        .bind::<Text, _>(&notice.body)
        .bind::<Text, _>(notice.deep_app)
        .bind::<Text, _>(&notice.deep_params)
        .execute(self.conn)
        .map_err(|error| format!("Notification insert error: {error}"))?;
        if inserted > 0 {
            return Ok(true);
        }
        let exists: BoolRow = diesel::sql_query(
            "SELECT EXISTS (SELECT 1 FROM user_notifications \
             WHERE user_id = $1 AND kind = $2 AND resource_type = $3 AND resource_id = $4) AS found",
        )
        .bind::<SqlUuid, _>(notice.recipient)
        .bind::<Text, _>(notice.kind)
        .bind::<Text, _>(notice.resource_type)
        .bind::<Text, _>(&notice.resource_id)
        .get_result(self.conn)
        .map_err(|error| format!("Notification verify error: {error}"))?;
        if !exists.found {
            return Err("notification_not_confirmed".to_string());
        }
        Ok(false)
    }
}

fn send_notification(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    task: &Task,
    recipient: Uuid,
    stage: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if !recipient_valid(conn, job.branch_id, recipient) {
        return Err("invalid_destination".to_string());
    }
    if !recipient_accepts_reminders(conn, recipient) {
        return Err("recipient_preference".to_string());
    }
    let (title, body) = notification_content(conn, recipient, task, stage, now);
    let key = delivery_key(job);
    let params = json!({"id": task.id.to_string(), "task_id": task.id.to_string()}).to_string();
    let draft = NotificationDraft {
        recipient,
        kind: REMINDER_KIND,
        resource_type: REMINDER_RESOURCE_TYPE,
        resource_id: key,
        title,
        body,
        deep_app: "tasks",
        deep_params: params,
    };
    // Mark provider acceptance first; a crash before the final update replays
    // with the same unique delivery key, so the visible notice is created once.
    diesel::sql_query(
        "UPDATE task_reminder_jobs SET status = 'provider_accepted', updated_at = $2, \
           next_attempt_at = $2, lease_expires_at = NULL WHERE id = $1",
    )
    .bind::<SqlUuid, _>(job.id)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| format!("Reminder acceptance error: {error}"))?;
    let inserted = {
        let mut sink = UserNotificationSink { conn: &mut *conn };
        sink.deliver(&draft)?
    };
    mark_delivered(conn, job, now, !inserted)
}

fn grace_delivery(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
) -> Result<Option<(String, Option<DateTime<Utc>>)>, String> {
    let row = diesel::sql_query(
        "SELECT status, delivered_at FROM task_reminder_jobs \
         WHERE task_id = $1 AND due_revision = $2 AND policy_id = $3 AND stage = 'grace' \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(job.task_id)
    .bind::<Int4, _>(job.due_revision)
    .bind::<SqlUuid, _>(job.policy_id)
    .get_result::<StageJobRow>(conn)
    .optional()
    .map_err(|error| format!("Reminder stage query error: {error}"))?;
    Ok(row.map(|row| (row.status, row.delivered_at)))
}

fn defer_job(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    next: DateTime<Utc>,
    reason: &str,
    now: DateTime<Utc>,
) -> Result<(), String> {
    let reverted_attempts = job.attempts.saturating_sub(1).max(0);
    diesel::sql_query(
        "UPDATE task_reminder_jobs SET status = 'queued', next_attempt_at = $2, \
           attempts = $3, last_error = $4, updated_at = $5, \
           claimed_by = NULL, claimed_at = NULL, lease_expires_at = NULL WHERE id = $1",
    )
    .bind::<SqlUuid, _>(job.id)
    .bind::<Timestamptz, _>(next)
    .bind::<Int4, _>(reverted_attempts)
    .bind::<Text, _>(reason)
    .bind::<Timestamptz, _>(now)
    .execute(conn)
    .map_err(|error| format!("Reminder defer error: {error}"))?;
    record_event(
        conn,
        job.branch_id,
        job.task_id,
        None,
        "escalation_waiting",
        json!({"stage": job.stage, "next_attempt_at": next, "reason": reason}),
    )
}

pub(crate) fn load_candidates(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Vec<BackupCandidate>, String> {
    let rows: Vec<CandidateRow> = diesel::sql_query(format!(
        "SELECT u.id AS id, u.is_active AS is_active, \
           (EXISTS (SELECT 1 FROM branches b JOIN organizations o ON o.org_id = b.org_id \
                    WHERE b.id = $1 \
                      AND (NOT EXISTS (SELECT 1 FROM user_organizations uo WHERE uo.user_id = u.id) \
                           OR EXISTS (SELECT 1 FROM user_organizations uo \
                                      WHERE uo.user_id = u.id AND uo.org_id = o.org_id))) \
            OR EXISTS (SELECT 1 FROM xrm_contacts c JOIN users cu ON cu.email = c.email \
                       WHERE cu.id = u.id AND c.branch_id = $1)) AS same_branch, \
           COALESCE((SELECT SUM(GREATEST(COALESCE(t.estimated_hours, 0) - COALESCE(t.actual_hours, 0), 0)) \
                     FROM tasks t WHERE t.assignee_id = u.id AND t.branch_id = $1 \
                       AND t.status NOT IN ({RISK_EXCLUDED_STATUS_SQL})), 0)::float8 AS committed_hours \
         FROM users u WHERE u.is_active = true",
        RISK_EXCLUDED_STATUS_SQL = RISK_EXCLUDED_STATUS_SQL,
    ))
    .bind::<SqlUuid, _>(branch_id)
    .load(conn)
    .map_err(|error| format!("Candidate query error: {error}"))?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let committed = row.committed_hours.unwrap_or(0.0);
            BackupCandidate {
                user_id: row.id,
                active: row.is_active,
                same_branch: row.same_branch,
                skills: Vec::new(),
                free_hours: (40.0 - committed).max(0.0),
                blocked: false,
            }
        })
        .collect())
}

pub(crate) fn task_skills(task: &Task) -> Vec<String> {
    task.tags
        .clone()
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .filter_map(|tag| tag.strip_prefix("skill:").map(|value| value.trim().to_string()))
        .filter(|value| !value.is_empty())
        .collect()
}

fn handle_redistribution(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    task: &Task,
    policy: &ReminderPolicy,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if !policy.permits_transfer() {
        return suppress_job(conn, job, "transfer_not_authorized", now);
    }
    let Some(grace) = grace_delivery(conn, job)? else {
        let _ = send_exception_notice(conn, job, task, policy, "grace_not_delivered", now);
        return suppress_job(conn, job, "grace_not_delivered", now);
    };
    if grace.0 != "delivered" {
        if matches!(grace.0.as_str(), "queued" | "claimed" | "provider_accepted") {
            return defer_job(conn, job, now + Duration::minutes(5), "grace_pending", now);
        }
        let _ = send_exception_notice(conn, job, task, policy, "grace_not_delivered", now);
        return suppress_job(conn, job, "grace_not_delivered", now);
    }
    let delivered_at = grace.1.unwrap_or(now);
    let target = add_business_minutes(delivered_at, policy.unanswered_business_minutes, policy);
    if now < target {
        return defer_job(conn, job, target, "unanswered_interval", now);
    }
    if latest_response_after(conn, task.id, delivered_at)? {
        return suppress_job(conn, job, "replied", now);
    }
    if let Some(blocker) = blocked_by_incomplete_dependency(conn, task)? {
        record_event(
            conn,
            job.branch_id,
            task.id,
            None,
            "blocker_routed",
            json!({"blocker_task_id": blocker}),
        )?;
        return suppress_job(conn, job, "blocked_dependency", now);
    }
    let remaining = match (task.estimated_hours, task.actual_hours) {
        (Some(estimate), actual) => Some((estimate - actual.unwrap_or(0.0)).max(0.0)),
        _ => Some(1.0),
    };
    let context = TaskContext {
        task_id: task.id,
        current_assignee: task.assignee_id,
        required_skills: task_skills(task),
        remaining_hours: remaining,
        blocked_by_incomplete_dependency: false,
        terminal: false,
    };
    let candidates = load_candidates(conn, task.branch_id)?;
    let preview = preview_redistribution(&context, &candidates, false);
    let Some(backup) = preview.proposed_assignee else {
        record_event(
            conn,
            job.branch_id,
            task.id,
            None,
            "redistribution_exception",
            json!({"reason": "no_eligible_backup", "excluded": preview.excluded}),
        )?;
        let _ = send_exception_notice(conn, job, task, policy, "no_eligible_backup", now);
        return suppress_job(conn, job, "no_eligible_backup", now);
    };
    let old_owner = task.assignee_id;
    let changed = diesel::sql_query(
        "UPDATE tasks SET assignee_id = $4, updated_at = $5 \
         WHERE id = $1 AND branch_id = $2 AND due_revision = $3 \
           AND assignee_id IS NOT DISTINCT FROM $6",
    )
    .bind::<SqlUuid, _>(task.id)
    .bind::<SqlUuid, _>(task.branch_id)
    .bind::<Int4, _>(task.due_revision)
    .bind::<SqlUuid, _>(backup)
    .bind::<Timestamptz, _>(now)
    .bind::<Nullable<SqlUuid>, _>(old_owner)
    .execute(conn)
    .map_err(|error| format!("Transfer update error: {error}"))?;
    if changed == 0 {
        return suppress_job(conn, job, "task_changed", now);
    }
    mark_delivered(conn, job, now, false)?;
    record_event(
        conn,
        job.branch_id,
        task.id,
        None,
        "transfer_executed",
        json!({"from": old_owner, "to": backup, "capacity": preview.eligible.first()}),
    )?;
    if let Some(updated) = load_task(conn, task.id, task.branch_id)? {
        reconcile_task_reminders(conn, &updated)?;
    }
    Ok(())
}

fn dispatch_job(
    conn: &mut PgConnection,
    job: &ReminderJobRow,
    now: DateTime<Utc>,
) -> Result<(), String> {
    let Some(task) = load_task(conn, job.task_id, job.branch_id)? else {
        return suppress_job(conn, job, "task_missing", now);
    };
    if crate::deadline_store::task_is_closed(&task) {
        return suppress_job(conn, job, "task_closed", now);
    }
    if is_paused_status(&task.status) {
        return suppress_job(conn, job, "task_paused", now);
    }
    if task.due_date.is_none() {
        return suppress_job(conn, job, "deadline_cleared", now);
    }
    if task.due_revision != job.due_revision {
        return suppress_job(conn, job, "deadline_changed", now);
    }
    let Some(policy) = load_policy_by_id(conn, job.policy_id)? else {
        return suppress_job(conn, job, "policy_missing", now);
    };
    if !policy.is_active_at(now) {
        return suppress_job(conn, job, "policy_inactive", now);
    }
    if job.stage == "escalation" && policy.escalation_lead_id != Some(job.recipient_id) {
        return suppress_job(conn, job, "lead_changed", now);
    }
    if task.assignee_id.is_none() && crate::deadline_store::stage_requires_owner(&job.stage) {
        record_event(
            conn,
            job.branch_id,
            task.id,
            None,
            "reminder_unassigned",
            json!({"stage": job.stage, "reason": "unassigned"}),
        )?;
        let _ = send_exception_notice(conn, job, &task, &policy, "unassigned", now);
        return suppress_job(conn, job, "unassigned", now);
    }
    if crate::deadline_store::stage_requires_owner(&job.stage)
        && task.assignee_id != Some(job.recipient_id)
    {
        let _ = send_exception_notice(conn, job, &task, &policy, "owner_changed", now);
        return suppress_job(conn, job, "owner_changed", now);
    }
    if !needs_owner_followup(&task.status) && job.stage != "escalation" {
        record_event(
            conn,
            job.branch_id,
            task.id,
            None,
            "blocker_routed",
            json!({"status": task.status}),
        )?;
        let _ = send_exception_notice(conn, job, &task, &policy, "blocked_dependency", now);
        return suppress_job(conn, job, "blocked_dependency", now);
    }
    // A followup can share a timestamp with the ETA that scheduled it.
    if job.stage != "escalation"
        && response_since(conn, task.id, job.created_at, job.stage != "followup")?
    {
        return suppress_job(conn, job, "replied", now);
    }

    match ReminderStage::parse(&job.stage) {
        Some(ReminderStage::Advance) | Some(ReminderStage::Grace) | Some(ReminderStage::Followup) => {
            if let Some(blocker) = blocked_by_incomplete_dependency(conn, &task)? {
                record_event(
                    conn,
                    job.branch_id,
                    task.id,
                    None,
                    "blocker_routed",
                    json!({"blocker_task_id": blocker}),
                )?;
                return suppress_job(conn, job, "blocked_dependency", now);
            }
            if !recipient_valid(conn, job.branch_id, job.recipient_id) {
                let _ = send_exception_notice(
                    conn,
                    job,
                    &task,
                    &policy,
                    "invalid_destination",
                    now,
                );
                return retry_or_fail(conn, job, &policy, "invalid_destination", true, now);
            }
            if !recipient_accepts_reminders(conn, job.recipient_id) {
                return suppress_job(conn, job, "recipient_preference", now);
            }
            match send_notification(conn, job, &task, job.recipient_id, &job.stage, now) {
                Ok(()) => Ok(()),
                Err(error) if error == "recipient_preference" => {
                    suppress_job(conn, job, &error, now)
                }
                Err(error)
                    if error == "invalid_destination" || error == "notification_not_confirmed" =>
                {
                    if error == "invalid_destination" {
                        let _ =
                            send_exception_notice(conn, job, &task, &policy, &error, now);
                    }
                    retry_or_fail(conn, job, &policy, &error, true, now)
                }
                Err(error) => retry_or_fail(conn, job, &policy, &error, false, now),
            }
        }
        Some(ReminderStage::Escalation) => {
            let Some(grace) = grace_delivery(conn, job)? else {
                let _ = send_exception_notice(conn, job, &task, &policy, "grace_not_delivered", now);
                return suppress_job(conn, job, "grace_not_delivered", now);
            };
            if grace.0 != "delivered" {
                if grace.0 == "provider_accepted" {
                    record_event(
                        conn,
                        job.branch_id,
                        task.id,
                        None,
                        "delivery_receipt_unknown",
                        json!({"stage": "grace", "status": grace.0}),
                    )?;
                }
                if matches!(grace.0.as_str(), "queued" | "claimed" | "provider_accepted") {
                    return defer_job(conn, job, now + Duration::minutes(5), "grace_pending", now);
                }
                record_event(
                    conn,
                    job.branch_id,
                    task.id,
                    None,
                    "escalation_delivery_fault",
                    json!({"stage": "grace", "status": grace.0}),
                )?;
                let _ = send_exception_notice(conn, job, &task, &policy, "grace_not_delivered", now);
                return suppress_job(conn, job, "grace_not_delivered", now);
            }
            let delivered_at = grace.1.unwrap_or(now);
            let target = add_business_minutes(
                delivered_at,
                policy.unanswered_business_minutes,
                &policy,
            );
            if now < target {
                return defer_job(conn, job, target, "unanswered_interval", now);
            }
            if latest_response_after(conn, task.id, delivered_at)? {
                return suppress_job(conn, job, "replied", now);
            }
            if let Some(blocker) = blocked_by_incomplete_dependency(conn, &task)? {
                record_event(
                    conn,
                    job.branch_id,
                    task.id,
                    None,
                    "blocker_routed",
                    json!({"blocker_task_id": blocker}),
                )?;
                return suppress_job(conn, job, "blocked_dependency", now);
            }
            if !recipient_valid(conn, job.branch_id, job.recipient_id) {
                record_event(
                    conn,
                    job.branch_id,
                    task.id,
                    None,
                    "escalation_exception",
                    json!({"reason": "no_valid_lead"}),
                )?;
                return suppress_job(conn, job, "no_valid_lead", now);
            }
            if !recipient_accepts_reminders(conn, job.recipient_id) {
                return suppress_job(conn, job, "recipient_preference", now);
            }
            match send_notification(conn, job, &task, job.recipient_id, "escalation", now) {
                Ok(()) => Ok(()),
                Err(error) if error == "recipient_preference" => {
                    suppress_job(conn, job, &error, now)
                }
                Err(error)
                    if error == "invalid_destination" || error == "notification_not_confirmed" =>
                {
                    retry_or_fail(conn, job, &policy, &error, true, now)
                }
                Err(error) => retry_or_fail(conn, job, &policy, &error, false, now),
            }
        }
        Some(ReminderStage::Redistribute) => handle_redistribution(conn, job, &task, &policy, now),
        None => suppress_job(conn, job, "unknown_stage", now),
    }
}

fn process_sync_at(state: &Arc<TasksState>, now: DateTime<Utc>) -> Result<usize, String> {
    let mut conn = state.pool.get().map_err(|error| format!("Pool error: {error}"))?;
    crate::deadline_store::sync_all_active_policy_tasks(&mut conn, now)?;
    let worker = format!("tasks-worker-{}", std::process::id());
    let rows: Vec<ClaimedJobRow> = diesel::sql_query(
        "WITH candidate AS ( \
            SELECT id FROM task_reminder_jobs \
            WHERE (status IN ('queued','provider_accepted') AND next_attempt_at <= $1) \
               OR (status = 'claimed' AND lease_expires_at IS NOT NULL AND lease_expires_at < $1) \
            ORDER BY next_attempt_at ASC, scheduled_for ASC \
            FOR UPDATE SKIP LOCKED LIMIT 20 \
         ) \
         UPDATE task_reminder_jobs job SET \
            status = 'claimed', claimed_by = $2, claimed_at = $1, \
            lease_expires_at = $1 + INTERVAL '5 minutes', \
            attempts = CASE WHEN job.status = 'claimed' THEN job.attempts ELSE job.attempts + 1 END, \
            updated_at = $1 \
         FROM candidate WHERE job.id = candidate.id \
         RETURNING job.id, job.branch_id, job.task_id, job.policy_id, job.recipient_id, \
                   job.due_revision, job.stage, job.scheduled_for, job.status, job.attempts, \
                   job.max_attempts, job.created_at",
    )
    .bind::<Timestamptz, _>(now)
    .bind::<Text, _>(&worker)
    .load::<ClaimedJobRow>(&mut conn)
    .map_err(|error| format!("Reminder claim error: {error}"))?;
    let mut processed = 0usize;
    for row in rows {
        let job = row.into_job();
        if let Err(error) = dispatch_job(&mut conn, &job, now) {
            log::error!("Reminder job {} failed: {}", job.id, error);
            let recovery = match load_policy_by_id(&mut conn, job.policy_id) {
                Ok(Some(policy)) => retry_or_fail(&mut conn, &job, &policy, &error, false, now),
                Ok(None) => suppress_job(&mut conn, &job, "policy_missing", now),
                Err(policy_error) => Err(policy_error),
            };
            if let Err(recovery_error) = recovery {
                log::error!("Reminder job {} recovery failed: {recovery_error}", job.id);
            }
        }
        processed += 1;
    }
    Ok(processed)
}

/// Runs one scheduler tick: reconciles active policies, claims due jobs and
/// dispatches them. Safe with multiple workers and process restarts.
pub async fn process_due_reminders(state: &Arc<TasksState>) -> Result<usize, String> {
    process_due_reminders_at(state, Utc::now()).await
}

/// Deterministic-clock entry point used by offline checks and replays: every
/// reconcile, claim, schedule and retry decision uses the supplied instant.
pub async fn process_due_reminders_at(
    state: &Arc<TasksState>,
    now: DateTime<Utc>,
) -> Result<usize, String> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || process_sync_at(&state, now))
        .await
        .map_err(|error| format!("Reminder worker join error: {error}"))?
}

/// Returns a compact monitoring summary for the Tasks UI/API.
pub(crate) fn monitoring_summary(
    conn: &mut PgConnection,
    branch_id: Uuid,
) -> Result<Value, String> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    #[derive(QueryableByName)]
    struct BucketRow {
        #[diesel(sql_type = Text)]
        label: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        n: i64,
    }
    let overdue = diesel::sql_query(format!(
        "SELECT count(*)::bigint AS n FROM tasks WHERE branch_id = $1 \
         AND status NOT IN ({RISK_EXCLUDED_STATUS_SQL}) AND {OVERDUE_DUE_SQL}",
        RISK_EXCLUDED_STATUS_SQL = RISK_EXCLUDED_STATUS_SQL,
        OVERDUE_DUE_SQL = OVERDUE_DUE_SQL,
    ))
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| format!("Monitoring query error: {error}"))?
    .n;
    let due_soon = diesel::sql_query(format!(
        "SELECT count(*)::bigint AS n FROM tasks WHERE branch_id = $1 \
         AND status NOT IN ({RISK_EXCLUDED_STATUS_SQL}) AND {DUE_SOON_DUE_SQL}",
        RISK_EXCLUDED_STATUS_SQL = RISK_EXCLUDED_STATUS_SQL,
        DUE_SOON_DUE_SQL = DUE_SOON_DUE_SQL,
    ))
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| format!("Monitoring query error: {error}"))?
    .n;
    let buckets: Vec<BucketRow> = diesel::sql_query(
        "SELECT status AS label, count(*)::bigint AS n FROM task_reminder_jobs \
         WHERE branch_id = $1 GROUP BY status ORDER BY status",
    )
    .bind::<SqlUuid, _>(branch_id)
    .load(conn)
    .map_err(|error| format!("Monitoring query error: {error}"))?;
    let exceptions = diesel::sql_query(
        "SELECT count(*)::bigint AS n FROM task_deadline_events \
         WHERE branch_id = $1 AND event_type IN ('escalation_exception','redistribution_exception')",
    )
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| format!("Monitoring query error: {error}"))?
    .n;
    Ok(json!({
        "overdue": overdue,
        "due_soon": due_soon,
        "reminders": buckets.into_iter().map(|row| json!({"status": row.label, "count": row.n})).collect::<Vec<_>>(),
        "exceptions": exceptions,
    }))
}


