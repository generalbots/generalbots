//! HTTP handlers for human-task deadline policies and owner replies
//! (#4301/#4304/#4305).

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::{DateTime, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

use crate::deadline::ReminderPolicy;
use crate::deadline_store::{
    acknowledge_pending_jobs, deadline_detail, describe_next_action, list_policies_for_task,
    load_policy_for_task, load_task, policy_draft, record_event, reconcile_task_reminders,
    save_policy, suppress_pending_jobs, suppress_pending_stage_jobs, task_is_closed,
    validate_policy_fields,
};
use crate::state::TasksState;
use crate::task_api::assignee;
use crate::task_api::deadline_rules::is_terminal_status;
use crate::task_api::handlers::{
    bad_request_response, engine_error_response, internal_error_response,
    invalid_task_id_response, not_found_response, resolve_branch,
};
use crate::task_api::viewer::viewer_user_id;
use crate::types::Task;

#[derive(Debug, Deserialize)]
pub struct PolicyRequest {
    pub action: Option<String>,
    pub mode: Option<String>,
    pub advance_minutes: Option<i64>,
    pub grace_minutes: Option<i64>,
    pub max_attempts: Option<i32>,
    pub retry_backoff_seconds: Option<i64>,
    pub timezone: Option<String>,
    pub workday_start_minute: Option<i32>,
    pub workday_end_minute: Option<i32>,
    pub weekend_days: Option<Vec<u32>>,
    pub holidays: Option<Vec<String>>,
    pub escalation_lead_id: Option<Uuid>,
    pub clear_escalation_lead: Option<bool>,
    pub unanswered_business_minutes: Option<i64>,
    pub pause_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub preview: Option<bool>,
    pub approval: Option<bool>,
    pub expected_updated_at: Option<DateTime<Utc>>,
    /// #4302 — stable retry key carried through the chat action to the event.
    pub request_id: Option<String>,
}

fn policy_json(policy: &ReminderPolicy) -> serde_json::Value {
    json!({
        "id": policy.id,
        "branch_id": policy.branch_id,
        "task_id": policy.task_id,
        "project_id": policy.project_id,
        "scope": policy.scope,
        "status": policy.status,
        "mode": policy.mode,
        "advance_minutes": policy.advance_minutes,
        "grace_minutes": policy.grace_minutes,
        "max_attempts": policy.max_attempts,
        "retry_backoff_seconds": policy.retry_backoff_seconds,
        "timezone": policy.timezone,
        "workday_start_minute": policy.workday_start_minute,
        "workday_end_minute": policy.workday_end_minute,
        "weekend_days": policy.weekend_days,
        "holidays": policy.holidays.iter().map(|d| d.format("%Y-%m-%d").to_string()).collect::<Vec<_>>(),
        "escalation_lead_id": policy.escalation_lead_id,
        "unanswered_business_minutes": policy.unanswered_business_minutes,
        "pause_at": policy.pause_at,
        "expires_at": policy.expires_at,
        "approved_by": policy.approved_by,
    })
}

fn apply_policy_request(
    policy: &mut ReminderPolicy,
    payload: &PolicyRequest,
) -> Result<(), String> {
    if let Some(mode) = payload.mode.as_deref() {
        policy.mode = mode.trim().to_string();
    }
    if let Some(value) = payload.advance_minutes {
        policy.advance_minutes = value;
    }
    if let Some(value) = payload.grace_minutes {
        policy.grace_minutes = value;
    }
    if let Some(value) = payload.max_attempts {
        policy.max_attempts = value;
    }
    if let Some(value) = payload.retry_backoff_seconds {
        policy.retry_backoff_seconds = value;
    }
    if let Some(value) = payload.timezone.as_deref() {
        policy.timezone = value.trim().to_string();
    }
    if let Some(value) = payload.workday_start_minute {
        policy.workday_start_minute = value;
    }
    if let Some(value) = payload.workday_end_minute {
        policy.workday_end_minute = value;
    }
    if let Some(value) = payload.weekend_days.as_ref() {
        policy.weekend_days = value
            .iter()
            .copied()
            .filter(|day| *day <= 6)
            .collect::<Vec<_>>();
    }
    if let Some(value) = payload.holidays.as_ref() {
        let mut holidays = Vec::new();
        for raw in value {
            let date = NaiveDate::parse_from_str(raw.trim(), "%Y-%m-%d")
                .map_err(|_| "Invalid holiday date".to_string())?;
            holidays.push(date);
        }
        policy.holidays = holidays;
    }
    if payload.clear_escalation_lead == Some(true) {
        policy.escalation_lead_id = None;
    } else if let Some(lead) = payload.escalation_lead_id {
        policy.escalation_lead_id = Some(lead);
    }
    if let Some(value) = payload.unanswered_business_minutes {
        policy.unanswered_business_minutes = value;
    }
    if payload.pause_at.is_some() {
        policy.pause_at = payload.pause_at;
    }
    if payload.expires_at.is_some() {
        policy.expires_at = payload.expires_at;
    }
    validate_policy_fields(policy)
}

fn parse_task_id(task_id: &str) -> Result<Uuid, Response> {
    task_id
        .parse::<Uuid>()
        .map_err(|_| invalid_task_id_response())
}

fn json_error(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({"error": code, "message": message}))).into_response()
}

#[derive(Debug)]
enum TxError {
    Db(diesel::result::Error),
    Message(String),
}

impl From<diesel::result::Error> for TxError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Db(error)
    }
}

impl TxError {
    fn into_message(self) -> String {
        match self {
            Self::Db(error) => format!("Transaction error: {error}"),
            Self::Message(message) => message,
        }
    }
}

pub async fn handle_task_deadline_detail(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
) -> Response {
    let id = match parse_task_id(&task_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    let task = match load_task(&mut conn, id, branch_id) {
        Ok(Some(task)) => task,
        Ok(None) => return not_found_response("Task not found".to_string()),
        Err(error) => return internal_error_response(error),
    };
    match deadline_detail(&mut conn, &task) {
        Ok(detail) => Json(json!({"task": task, "deadline": detail})).into_response(),
        Err(error) => internal_error_response(error),
    }
}

pub async fn handle_task_policy(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<PolicyRequest>,
) -> Response {
    let id = match parse_task_id(&task_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    let task = match load_task(&mut conn, id, branch_id) {
        Ok(Some(task)) => task,
        Ok(None) => return not_found_response("Task not found".to_string()),
        Err(error) => return internal_error_response(error),
    };
    let viewer = viewer_user_id(&mut conn, &headers);
    let action = payload
        .action
        .as_deref()
        .unwrap_or("approve")
        .trim()
        .to_ascii_lowercase();
    if action == "inspect" {
        return match deadline_detail(&mut conn, &task) {
            Ok(detail) => Json(json!({"task": task, "deadline": detail})).into_response(),
            Err(error) => internal_error_response(error),
        };
    }
    if viewer.is_none() && action != "preview" && payload.preview != Some(true) {
        return json_error(StatusCode::UNAUTHORIZED, "auth_required", "Sign in to change reminder policy");
    }
    let existing = match list_policies_for_task(&mut conn, task.id, branch_id) {
        Ok(rows) => rows.into_iter().next(),
        Err(error) => return internal_error_response(error),
    };
    let mut draft = policy_draft(branch_id, Some(task.id), task.project_id, existing);
    draft.task_id = Some(task.id);
    draft.scope = "task".to_string();
    if let Err(error) = apply_policy_request(&mut draft, &payload) {
        return bad_request_response(error);
    }
    if let Some(expected) = payload.expected_updated_at {
        if task.updated_at != Some(expected) {
            return json_error(StatusCode::CONFLICT, "conflict", "Task changed since preview");
        }
    }
    if let Some(lead) = draft.escalation_lead_id {
        if let Err(rejection) = assignee::resolve_assignee(&mut conn, branch_id, lead) {
            return bad_request_response(rejection.message().to_string());
        }
    }
    let is_preview = action == "preview" || payload.preview == Some(true);
    let request_id = payload
        .request_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let due = match task.due_date {
        Some(due) => due,
        None => return bad_request_response("Set a task deadline before scheduling reminders".to_string()),
    };
    let plan = describe_next_action(due, task.assignee_id, &draft, Utc::now());
    if is_preview {
        return Json(json!({
            "preview": true,
            "task_id": task.id,
            "task_updated_at": task.updated_at,
            "owner_id": task.assignee_id,
            "policy": policy_json(&draft),
            "next_action": plan,
            "writes": 0,
            "sends": 0,
        }))
        .into_response();
    }
    match action.as_str() {
        "pause" => {
            draft.status = "paused".to_string();
            draft.pause_at = Some(Utc::now());
            draft.approved_by = viewer;
            if let Err(error) = validate_policy_fields(&draft) {
                return bad_request_response(error);
            }
            let tx = conn.transaction::<(), TxError, _>(|conn| {
                save_policy(conn, &draft, viewer).map_err(TxError::Message)?;
                suppress_pending_jobs(conn, branch_id, task.id, "policy_paused", viewer)
                    .map_err(TxError::Message)?;
                record_event(
                    conn,
                    branch_id,
                    task.id,
                    viewer,
                    "policy_paused",
                    json!({"policy_id": draft.id, "request_id": request_id.clone(), "task_updated_at": task.updated_at}),
                )
                .map_err(TxError::Message)?;
                Ok(())
            });
            if let Err(error) = tx {
                return internal_error_response(error.into_message());
            }
        }
        "resume" | "approve" => {
            draft.status = "active".to_string();
            if action == "resume" {
                draft.pause_at = None;
            } else if payload.pause_at.is_none() {
                draft.pause_at = None;
            }
            draft.approved_by = viewer;
            if let Err(error) = validate_policy_fields(&draft) {
                return bad_request_response(error);
            }
            let tx = conn.transaction::<(), TxError, _>(|conn| {
                save_policy(conn, &draft, viewer).map_err(TxError::Message)?;
                record_event(
                    conn,
                    branch_id,
                    task.id,
                    viewer,
                    if action == "approve" { "policy_approved" } else { "policy_resumed" },
                    json!({"policy_id": draft.id, "mode": draft.mode, "preview": plan, "request_id": request_id.clone(), "task_updated_at": task.updated_at}),
                )
                .map_err(TxError::Message)?;
                reconcile_task_reminders(conn, &task).map_err(TxError::Message)?;
                Ok(())
            });
            if let Err(error) = tx {
                return internal_error_response(error.into_message());
            }
        }
        _ => return bad_request_response("Unknown policy action".to_string()),
    }
    match deadline_detail(&mut conn, &task) {
        Ok(detail) => Json(json!({"task": task, "task_updated_at": task.updated_at, "deadline": detail, "policy": policy_json(&draft), "request_id": request_id})).into_response(),
        Err(error) => internal_error_response(error),
    }
}

#[derive(Debug, Deserialize)]
pub struct RespondRequest {
    pub request_id: Option<String>,
    pub kind: String,
    pub message: Option<String>,
    pub proposed_eta: Option<DateTime<Utc>>,
    pub blocker_task_id: Option<Uuid>,
    pub reminder_id: Option<Uuid>,
    pub expected_updated_at: Option<DateTime<Utc>>,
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

enum ResponseTxOutcome {
    Inserted(ResponseRow, Option<Box<ReminderPolicy>>),
    Duplicate(ResponseRow),
}

fn response_json(row: &ResponseRow) -> serde_json::Value {
    json!({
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
    })
}

const RESPONSE_COLUMNS: &str = "id, kind, message, proposed_eta, blocker_task_id, reminder_id, decision, decided_by, decided_at, created_at";

fn load_response(
    conn: &mut PgConnection,
    task_id: Uuid,
    request_id: &str,
) -> Result<Option<ResponseRow>, String> {
    let sql = format!(
        "SELECT {RESPONSE_COLUMNS} FROM task_deadline_responses \
         WHERE task_id = $1 AND request_id = $2"
    );
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(task_id)
        .bind::<Text, _>(request_id)
        .get_result::<ResponseRow>(conn)
        .optional()
        .map_err(|error| format!("Response query error: {error}"))
}

fn notification_params(task_id: Uuid) -> String {
    json!({"id": task_id.to_string(), "task_id": task_id.to_string()}).to_string()
}

fn due_text(task: &Task, override_instant: Option<DateTime<Utc>>) -> String {
    let instant = override_instant.or(task.due_date);
    match instant {
        Some(value) => format!(
            "{} ({})",
            value.format("%Y-%m-%d %H:%M UTC"),
            task.due_timezone.as_deref().unwrap_or("UTC")
        ),
        None => String::new(),
    }
}

fn notify_once(
    conn: &mut PgConnection,
    recipient: Uuid,
    task: &Task,
    kind: &str,
    resource_id: &str,
    title_key: &str,
    body_key: &str,
    due: &str,
) -> Result<bool, String> {
    let locale = crate::deadline_delivery::locale_for_user(conn, recipient);
    let title = botlib::i18n::translate(&locale, title_key, &[]);
    let body = botlib::i18n::translate(
        &locale,
        body_key,
        &[
            ("task", task.title.as_str()),
            ("due", due),
            ("timezone", task.due_timezone.as_deref().unwrap_or("UTC")),
        ],
    );
    let inserted = diesel::sql_query(
        "INSERT INTO user_notifications \
         (user_id, org_id, kind, resource_type, resource_id, title, body, deep_app, deep_params, actor_id) \
         VALUES ($1, NULL, $2, $2, $3, $4, $5, 'tasks', $6::jsonb, NULL) \
         ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(recipient)
    .bind::<Text, _>(kind)
    .bind::<Text, _>(resource_id)
    .bind::<Text, _>(&title)
    .bind::<Text, _>(&body)
    .bind::<Text, _>(notification_params(task.id))
    .execute(conn)
    .map_err(|error| format!("Notification insert error: {error}"))?;
    Ok(inserted > 0)
}

pub async fn handle_task_response(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<RespondRequest>,
) -> Response {
    let id = match parse_task_id(&task_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    let Some(caller) = viewer_user_id(&mut conn, &headers) else {
        return json_error(StatusCode::UNAUTHORIZED, "auth_required", "Sign in to answer a reminder");
    };
    let task = match load_task(&mut conn, id, branch_id) {
        Ok(Some(task)) => task,
        Ok(None) => return not_found_response("Task not found".to_string()),
        Err(error) => return internal_error_response(error),
    };
    let request_id = payload
        .request_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    if task.assignee_id != Some(caller) {
        return json_error(StatusCode::FORBIDDEN, "former_owner", "Only the current owner can answer this reminder");
    }
    if let Ok(Some(existing)) = load_response(&mut conn, task.id, &request_id) {
        return Json(json!({
            "response": response_json(&existing),
            "duplicate": true,
            "task": task,
        }))
        .into_response();
    }
    if task_is_closed(&task) {
        return json_error(StatusCode::CONFLICT, "task_closed", "This task is already closed");
    }
    if let Some(expected) = payload.expected_updated_at {
        if task.updated_at != Some(expected) {
            return json_error(StatusCode::CONFLICT, "conflict", "Task changed since the reminder was opened");
        }
    }
    if let Some(reminder_id) = payload.reminder_id {
        #[derive(QueryableByName)]
        struct ReminderCheck {
            #[diesel(sql_type = SqlUuid)]
            recipient_id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Int4)]
            due_revision: i32,
            #[diesel(sql_type = Text)]
            status: String,
        }
        let reminder = diesel::sql_query(
            "SELECT recipient_id, due_revision, status FROM task_reminder_jobs \
             WHERE id = $1 AND task_id = $2 AND branch_id = $3",
        )
        .bind::<SqlUuid, _>(reminder_id)
        .bind::<SqlUuid, _>(task.id)
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<ReminderCheck>(&mut conn)
        .optional();
        match reminder {
            Ok(Some(row)) if row.recipient_id == caller => {
                if row.due_revision != task.due_revision
                    || matches!(row.status.as_str(), "suppressed" | "failed")
                {
                    return json_error(
                        StatusCode::GONE,
                        "reminder_expired",
                        "This reminder link has expired",
                    );
                }
            }
            Ok(Some(_)) => {
                return json_error(StatusCode::FORBIDDEN, "not_recipient", "This reminder belongs to another person");
            }
            Ok(None) => {
                return json_error(StatusCode::NOT_FOUND, "reminder_not_found", "Reminder not found");
            }
            Err(error) => return internal_error_response(format!("Reminder query error: {error}")),
        }
    }
    let kind = payload.kind.trim().to_ascii_lowercase();
    if !matches!(kind.as_str(), "acknowledge" | "eta" | "blocker" | "request_help" | "complete") {
        return bad_request_response("Unknown response kind".to_string());
    }
    if kind == "eta" && payload.proposed_eta.is_none() {
        return bad_request_response("A proposed ETA is required".to_string());
    }
    if kind == "blocker" {
        if let Some(blocker_id) = payload.blocker_task_id {
            if blocker_id == task.id {
                return bad_request_response("A task cannot block itself".to_string());
            }
            match load_task(&mut conn, blocker_id, branch_id) {
                Ok(Some(_)) => {}
                Ok(None) => return bad_request_response("Blocking task not found in this workspace".to_string()),
                Err(error) => return internal_error_response(error),
            }
        }
    }
    let decision = if kind == "eta" || kind == "blocker" {
        "pending_review"
    } else {
        "recorded"
    };
    let insert_sql = format!(
        "INSERT INTO task_deadline_responses \
         (task_id, branch_id, owner_id, request_id, kind, message, proposed_eta, blocker_task_id, reminder_id, decision) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
         ON CONFLICT (task_id, request_id) DO NOTHING \
         RETURNING {RESPONSE_COLUMNS}"
    );
    let tx = conn.transaction::<ResponseTxOutcome, TxError, _>(|conn| {
        let inserted = diesel::sql_query(&insert_sql)
            .bind::<SqlUuid, _>(task.id)
            .bind::<SqlUuid, _>(branch_id)
            .bind::<SqlUuid, _>(caller)
            .bind::<Text, _>(&request_id)
            .bind::<Text, _>(&kind)
            .bind::<Nullable<Text>, _>(payload.message.as_deref())
            .bind::<Nullable<Timestamptz>, _>(payload.proposed_eta)
            .bind::<Nullable<SqlUuid>, _>(payload.blocker_task_id)
            .bind::<Nullable<SqlUuid>, _>(payload.reminder_id)
            .bind::<Text, _>(decision)
            .get_result::<ResponseRow>(conn)
            .optional()?;
        match inserted {
            Some(row) => {
                record_event(
                    conn,
                    branch_id,
                    task.id,
                    Some(caller),
                    "owner_response",
                    json!({"response_id": row.id, "request_id": request_id, "kind": kind, "proposed_eta": row.proposed_eta}),
                )
                .map_err(TxError::Message)?;
                // Any valid reply acknowledges pending reminders immediately.
                acknowledge_pending_jobs(conn, branch_id, task.id, "replied", Some(caller))
                    .map_err(TxError::Message)?;
                let policy = load_policy_for_task(conn, &task).map_err(TxError::Message)?;
                // Commit the followup with the reply. An idempotent retry returns
                // the existing response without re-running scheduling.
                if let ("eta", Some(policy), Some(eta)) =
                    (kind.as_str(), policy.as_ref(), row.proposed_eta)
                {
                    let scheduled = diesel::sql_query(
                        "INSERT INTO task_reminder_jobs \
                         (branch_id, task_id, policy_id, recipient_id, due_revision, stage, \
                          scheduled_for, status, attempts, max_attempts, next_attempt_at, created_at, updated_at) \
                         VALUES ($1, $2, $3, $4, $5, 'followup', $6, 'queued', 0, $7, $6, $8, $8) \
                         ON CONFLICT (task_id, due_revision, recipient_id, policy_id, stage) \
                         DO UPDATE SET scheduled_for = EXCLUDED.scheduled_for, \
                           status = 'queued', attempts = 0, next_attempt_at = EXCLUDED.scheduled_for, \
                           last_error = NULL, delivered_at = NULL, \
                           created_at = EXCLUDED.created_at, updated_at = EXCLUDED.updated_at, \
                           claimed_by = NULL, claimed_at = NULL, lease_expires_at = NULL \
                         WHERE task_reminder_jobs.status IN ('suppressed','delivered','failed','acknowledged')",
                    )
                    .bind::<SqlUuid, _>(branch_id)
                    .bind::<SqlUuid, _>(task.id)
                    .bind::<SqlUuid, _>(policy.id)
                    .bind::<SqlUuid, _>(caller)
                    .bind::<diesel::sql_types::Int4, _>(task.due_revision)
                    .bind::<Timestamptz, _>(eta)
                    .bind::<diesel::sql_types::Int4, _>(policy.max_attempts)
                    .bind::<Timestamptz, _>(row.created_at)
                    .execute(conn)?;
                    if scheduled != 1 {
                        return Err(TxError::Message("ETA followup was not scheduled".to_string()));
                    }
                }
                Ok(ResponseTxOutcome::Inserted(row, policy.map(Box::new)))
            }
            None => {
                let existing = load_response(conn, task.id, &request_id)
                    .map_err(TxError::Message)?
                    .ok_or_else(|| TxError::Message("Response was not persisted".to_string()))?;
                Ok(ResponseTxOutcome::Duplicate(existing))
            }
        }
    });
    let (row, existing_policy) = match tx {
        Ok(ResponseTxOutcome::Inserted(row, policy)) => (row, policy),
        Ok(ResponseTxOutcome::Duplicate(existing)) => {
            return Json(json!({"response": response_json(&existing), "duplicate": true, "task": task})).into_response();
        }
        Err(error) => return internal_error_response(error.into_message()),
    };
    match kind.as_str() {
        "eta" => {
            if let Some(policy) = existing_policy.as_ref() {
                let lead = policy.escalation_lead_id.filter(|lead| *lead != caller);
                match lead {
                    Some(lead) if assignee::resolve_assignee(&mut conn, branch_id, lead).is_ok() => {
                        let _ = notify_once(
                            &mut conn,
                            lead,
                            &task,
                            "task_eta_review",
                            &format!("task:{}:eta:{}", task.id, row.id),
                            "tasks-reminder-title",
                            "tasks-eta-review-body",
                            &due_text(&task, row.proposed_eta),
                        );
                        let _ = record_event(
                            &mut conn,
                            branch_id,
                            task.id,
                            Some(caller),
                            "eta_pending_review",
                            json!({"response_id": row.id, "lead_id": lead}),
                        );
                    }
                    _ => {
                        let _ = record_event(
                            &mut conn,
                            branch_id,
                            task.id,
                            Some(caller),
                            "eta_review_exception",
                            json!({"reason": "no_valid_lead", "response_id": row.id}),
                        );
                    }
                }
            } else {
                let _ = record_event(
                    &mut conn,
                    branch_id,
                    task.id,
                    Some(caller),
                    "eta_review_exception",
                    json!({"reason": "no_active_policy", "response_id": row.id}),
                );
            }
        }
        "blocker" => {
            let mut routed_blocker = None;
            if let Some(blocker_id) = row.blocker_task_id {
                if let Ok(Some(blocker)) = load_task(&mut conn, blocker_id, branch_id) {
                    let incomplete = !is_terminal_status(&blocker.status);
                    if incomplete {
                        let _ = diesel::sql_query(
                            "UPDATE tasks SET dependencies = array_append(\
                               COALESCE(dependencies, ARRAY[]::uuid[]), $2::uuid), \
                               updated_at = $3 \
                             WHERE id = $1 AND branch_id = $4 \
                               AND NOT ($2::uuid = ANY(COALESCE(dependencies, ARRAY[]::uuid[])))",
                        )
                        .bind::<SqlUuid, _>(task.id)
                        .bind::<SqlUuid, _>(blocker.id)
                        .bind::<Timestamptz, _>(Utc::now())
                        .bind::<SqlUuid, _>(branch_id)
                        .execute(&mut conn)
                        .ok();
                        let _ = suppress_pending_jobs(
                            &mut conn,
                            branch_id,
                            task.id,
                            "blocked_dependency",
                            Some(caller),
                        );
                        let blocker_owner = blocker
                            .assignee_id
                            .filter(|owner| *owner != caller)
                            .filter(|owner| {
                                assignee::resolve_assignee(&mut conn, branch_id, *owner).is_ok()
                            });
                        if let Some(blocker_owner) = blocker_owner {
                            let _ = notify_once(
                                &mut conn,
                                blocker_owner,
                                &blocker,
                                "task_blocker_request",
                                &format!("task:{}:response:{}", task.id, row.id),
                                "tasks-reminder-title",
                                "tasks-blocker-request-body",
                                &due_text(&blocker, None),
                            );
                        } else {
                            let lead = existing_policy
                                .as_ref()
                                .and_then(|policy| policy.escalation_lead_id)
                                .filter(|lead| *lead != caller)
                                .filter(|lead| {
                                    assignee::resolve_assignee(&mut conn, branch_id, *lead).is_ok()
                                });
                            if let Some(lead) = lead {
                                let _ = notify_once(
                                    &mut conn,
                                    lead,
                                    &task,
                                    "task_blocker_exception",
                                    &format!("task:{}:response:{}", task.id, row.id),
                                    "tasks-reminder-title",
                                    "tasks-blocker-exception-body",
                                    &due_text(&task, None),
                                );
                            } else {
                                let _ = record_event(
                                    &mut conn,
                                    branch_id,
                                    task.id,
                                    Some(caller),
                                    "blocker_exception",
                                    json!({"reason": "no_valid_resolver", "response_id": row.id, "blocker_task_id": blocker.id}),
                                );
                            }
                        }
                    }
                    routed_blocker = Some((blocker.id, blocker.status, blocker.assignee_id));
                }
            }
            if let Some((blocker_id, blocker_status, blocker_owner)) = routed_blocker {
                let _ = record_event(
                    &mut conn,
                    branch_id,
                    task.id,
                    Some(caller),
                    "blocker_routed",
                    json!({"blocker_task_id": blocker_id, "blocker_status": blocker_status, "blocker_owner_id": blocker_owner, "response_id": row.id}),
                );
            } else {
                let lead = existing_policy
                    .as_ref()
                    .and_then(|policy| policy.escalation_lead_id)
                    .filter(|lead| *lead != caller)
                    .filter(|lead| assignee::resolve_assignee(&mut conn, branch_id, *lead).is_ok());
                if let Some(lead) = lead {
                    let _ = notify_once(
                        &mut conn,
                        lead,
                        &task,
                        "task_blocker_exception",
                        &format!("task:{}:response:{}", task.id, row.id),
                        "tasks-reminder-title",
                        "tasks-blocker-exception-body",
                        &due_text(&task, None),
                    );
                } else {
                    let _ = record_event(
                        &mut conn,
                        branch_id,
                        task.id,
                        Some(caller),
                        "blocker_exception",
                        json!({"reason": "no_valid_resolver", "response_id": row.id}),
                    );
                }
                let _ = record_event(
                    &mut conn,
                    branch_id,
                    task.id,
                    Some(caller),
                    "blocker_routed",
                    json!({"response_id": row.id}),
                );
            }
        }
        "complete" => {
            let engine = crate::task_api::engine::TaskEngine::new(state.clone());
            match engine.complete_task(task.id, branch_id) {
                Ok(updated) => {
                    let _ = record_event(
                        &mut conn,
                        branch_id,
                        task.id,
                        Some(caller),
                        "task_completed_by_owner",
                        json!({"response_id": row.id}),
                    );
                    let _ = suppress_pending_jobs(
                        &mut conn,
                        branch_id,
                        task.id,
                        "task_closed",
                        Some(caller),
                    );
                    let _ = reconcile_task_reminders(&mut conn, &updated);
                }
                Err(error) => return engine_error_response(error),
            }
        }
        "request_help" => {
            let lead = existing_policy
                .as_ref()
                .and_then(|policy| policy.escalation_lead_id)
                .filter(|lead| *lead != caller)
                .filter(|lead| assignee::resolve_assignee(&mut conn, branch_id, *lead).is_ok());
            if let Some(lead) = lead {
                let _ = notify_once(
                    &mut conn,
                    lead,
                    &task,
                    "task_help_request",
                    &format!("task:{}:response:{}", task.id, row.id),
                    "tasks-reminder-title",
                    "tasks-help-request-body",
                    &due_text(&task, None),
                );
            } else {
                let _ = record_event(
                    &mut conn,
                    branch_id,
                    task.id,
                    Some(caller),
                    "help_exception",
                    json!({"reason": "no_valid_lead", "response_id": row.id}),
                );
            }
            let _ = record_event(
                &mut conn,
                branch_id,
                task.id,
                Some(caller),
                "help_requested",
                json!({"response_id": row.id}),
            );
        }
        "acknowledge" => {
            let _ = record_event(
                &mut conn,
                branch_id,
                task.id,
                Some(caller),
                "owner_acknowledged",
                json!({"response_id": row.id}),
            );
        }
        _ => {}
    }
    let refreshed = load_task(&mut conn, task.id, branch_id).ok().flatten().unwrap_or(task);
    let detail = deadline_detail(&mut conn, &refreshed).unwrap_or(serde_json::Value::Null);
    Json(json!({
        "response": response_json(&row),
        "duplicate": false,
        "task": refreshed,
        "deadline": detail,
    }))
    .into_response()
}

#[derive(Debug, Deserialize)]
pub struct ApproveEtaRequest {
    pub response_id: Uuid,
    pub decision: String,
    pub expected_updated_at: Option<DateTime<Utc>>,
}

pub async fn handle_approve_eta(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    Json(payload): Json<ApproveEtaRequest>,
) -> Response {
    let id = match parse_task_id(&task_id) {
        Ok(id) => id,
        Err(response) => return response,
    };
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    let Some(caller) = viewer_user_id(&mut conn, &headers) else {
        return json_error(StatusCode::UNAUTHORIZED, "auth_required", "Sign in to review a proposed ETA");
    };
    let task = match load_task(&mut conn, id, branch_id) {
        Ok(Some(task)) => task,
        Ok(None) => return not_found_response("Task not found".to_string()),
        Err(error) => return internal_error_response(error),
    };
    if task_is_closed(&task) {
        return json_error(StatusCode::CONFLICT, "task_closed", "This task is already closed");
    }
    if let Some(expected) = payload.expected_updated_at {
        if task.updated_at != Some(expected) {
            return json_error(StatusCode::CONFLICT, "conflict", "Task changed since the ETA was proposed");
        }
    }
    #[derive(QueryableByName)]
    struct EtaRow {
        #[diesel(sql_type = SqlUuid)]
        id: Uuid,
        #[diesel(sql_type = SqlUuid)]
        owner_id: Uuid,
        #[diesel(sql_type = Nullable<Timestamptz>)]
        proposed_eta: Option<DateTime<Utc>>,
        #[diesel(sql_type = Text)]
        decision: String,
    }
    let eta = match diesel::sql_query(
        "SELECT id, owner_id, proposed_eta, decision FROM task_deadline_responses \
         WHERE id = $1 AND task_id = $2 AND kind = 'eta'",
    )
    .bind::<SqlUuid, _>(payload.response_id)
    .bind::<SqlUuid, _>(task.id)
    .get_result::<EtaRow>(&mut conn)
    .optional()
    {
        Ok(Some(row)) => row,
        Ok(None) => return not_found_response("Proposed ETA not found".to_string()),
        Err(error) => return internal_error_response(format!("ETA query error: {error}")),
    };
    if eta.owner_id == caller {
        return json_error(StatusCode::FORBIDDEN, "self_review", "Another workspace member must review this ETA");
    }
    if eta.decision != "pending_review" && eta.decision != "recorded" {
        return json_error(StatusCode::CONFLICT, "already_decided", "This ETA was already reviewed");
    }
    if let Ok(Some(policy)) = load_policy_for_task(&mut conn, &task) {
        if let Some(lead) = policy.escalation_lead_id {
            if lead != caller {
                return json_error(
                    StatusCode::FORBIDDEN,
                    "not_reviewer",
                    "Only the designated lead can review this ETA",
                );
            }
        }
    }
    let decision = payload.decision.trim().to_ascii_lowercase();
    let now = Utc::now();
    match decision.as_str() {
        "accept" => {
            let Some(proposed) = eta.proposed_eta else {
                return bad_request_response("Proposed ETA is missing".to_string());
            };
            let rows = diesel::sql_query(
                "UPDATE tasks SET due_date = $3, due_all_day = false, due_date_only = NULL, \
                   original_due_date = COALESCE(original_due_date, due_date), \
                   due_timezone = COALESCE(due_timezone, 'UTC'), \
                   due_revision = due_revision + 1, updated_at = $4 \
                 WHERE id = $1 AND branch_id = $2 \
                   AND ($5::timestamptz IS NULL OR updated_at = $5)",
            )
            .bind::<SqlUuid, _>(task.id)
            .bind::<SqlUuid, _>(branch_id)
            .bind::<Timestamptz, _>(proposed)
            .bind::<Timestamptz, _>(now)
            .bind::<Nullable<Timestamptz>, _>(payload.expected_updated_at)
            .execute(&mut conn);
            match rows {
                Ok(0) => return json_error(StatusCode::CONFLICT, "conflict", "Task changed; reopen the review"),
                Ok(_) => {}
                Err(error) => return internal_error_response(format!("ETA apply error: {error}")),
            }
            let _ = diesel::sql_query(
                "UPDATE task_deadline_responses SET decision = 'accepted', decided_by = $3, decided_at = $4 \
                 WHERE id = $1 AND task_id = $2 AND decision IN ('pending_review','recorded')",
            )
            .bind::<SqlUuid, _>(eta.id)
            .bind::<SqlUuid, _>(task.id)
            .bind::<SqlUuid, _>(caller)
            .bind::<Timestamptz, _>(now)
            .execute(&mut conn);
            let _ = record_event(
                &mut conn,
                branch_id,
                task.id,
                Some(caller),
                "eta_accepted",
                json!({"response_id": eta.id, "proposed_eta": proposed, "previous_due": task.due_date, "decided_by": caller}),
            );
            if let Ok(Some(updated)) = load_task(&mut conn, task.id, branch_id) {
                let _ = suppress_pending_jobs(&mut conn, branch_id, task.id, "deadline_changed", Some(caller));
                let _ = reconcile_task_reminders(&mut conn, &updated);
            }
        }
        "reject" => {
            let _ = diesel::sql_query(
                "UPDATE task_deadline_responses SET decision = 'rejected', decided_by = $3, decided_at = $4 \
                 WHERE id = $1 AND task_id = $2 AND decision IN ('pending_review','recorded')",
            )
            .bind::<SqlUuid, _>(eta.id)
            .bind::<SqlUuid, _>(task.id)
            .bind::<SqlUuid, _>(caller)
            .bind::<Timestamptz, _>(now)
            .execute(&mut conn);
            let _ = record_event(
                &mut conn,
                branch_id,
                task.id,
                Some(caller),
                "eta_rejected",
                json!({"response_id": eta.id, "proposed_eta": eta.proposed_eta, "original_due": task.due_date, "decided_by": caller}),
            );
            if let Err(error) = suppress_pending_stage_jobs(
                &mut conn,
                branch_id,
                task.id,
                "followup",
                "eta_rejected",
                Some(caller),
            ) {
                return internal_error_response(error);
            }
        }
        _ => return bad_request_response("decision must be accept or reject".to_string()),
    }
    let refreshed = match load_task(&mut conn, task.id, branch_id) {
        Ok(Some(updated)) => updated,
        Ok(None) => task,
        Err(error) => return internal_error_response(error),
    };
    match deadline_detail(&mut conn, &refreshed) {
        Ok(detail) => Json(json!({"decision": decision, "deadline": detail})).into_response(),
        Err(error) => internal_error_response(error),
    }
}
