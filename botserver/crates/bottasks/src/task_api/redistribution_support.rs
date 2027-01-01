//! Shared response, candidate loading and notification helpers for the
//! redistribution preview/execute endpoints (#4311).

use axum::{
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Json, Response},
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::task_api::handlers::internal_error_response;
use crate::task_api::redistribution::{
    RedistributionCandidateInput, RedistributionEvaluation, RedistributionPolicy,
    RedistributionTask,
};
use crate::task_api::redistribution_candidates::{
    load_authoritative_candidates, TaskSnapshot,
};

/// Client hints are optional selectors; the server expands the authoritative
/// branch pool when none are supplied. Bounds keep a stale/broken client from
/// freezing the worker or triggering a size-limit failure mid-request.
pub(crate) const MAX_CANDIDATE_HINTS: usize = 128;

#[derive(QueryableByName)]
pub(crate) struct StoredResultRow {
    #[diesel(sql_type = Nullable<Text>)]
    pub result: Option<String>,
}

#[derive(QueryableByName)]
pub(crate) struct UpdatedAtRow {
    #[diesel(sql_type = Nullable<Timestamptz>)]
    pub updated_at: Option<DateTime<Utc>>,
}

pub(crate) enum ExecuteError {
    BadRequest(String),
    Unauthorized(String),
    Forbidden(String),
    NotFound,
    Conflict(Value),
    Database(String),
}

impl From<diesel::result::Error> for ExecuteError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Database(error.to_string())
    }
}

pub(crate) fn error_response(status: StatusCode, code: &str, message: &str) -> Response {
    (status, Json(json!({"error": code, "message": message}))).into_response()
}

pub(crate) fn rejection_response(rejection: JsonRejection) -> Response {
    let status = rejection.status();
    if status == StatusCode::PAYLOAD_TOO_LARGE {
        error_response(
            status,
            "payload_too_large",
            "Redistribution request is too large; omit candidate hints so the server loads the authoritative backup pool from storage",
        )
    } else {
        error_response(status, "bad_request", &rejection.body_text())
    }
}

pub(crate) fn validate_candidate_hints(
    candidates: &[RedistributionCandidateInput],
) -> Result<(), Response> {
    if candidates.len() > MAX_CANDIDATE_HINTS {
        return Err(error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "payload_too_large",
            "Too many candidate hints; omit candidates so the server loads the authoritative backup pool from storage",
        ));
    }
    Ok(())
}

pub(crate) fn execute_error_response(error: ExecuteError) -> Response {
    match error {
        ExecuteError::BadRequest(message) => {
            error_response(StatusCode::BAD_REQUEST, "bad_request", &message)
        }
        ExecuteError::Unauthorized(message) => {
            error_response(StatusCode::UNAUTHORIZED, "auth_required", &message)
        }
        ExecuteError::Forbidden(message) => {
            error_response(StatusCode::FORBIDDEN, "forbidden", &message)
        }
        ExecuteError::NotFound => {
            error_response(StatusCode::NOT_FOUND, "not_found", "Task not found")
        }
        ExecuteError::Conflict(value) => (StatusCode::CONFLICT, Json(value)).into_response(),
        ExecuteError::Database(message) => {
            log::error!("Task redistribution failed: {message}");
            internal_error_response("Could not update task redistribution".to_string())
        }
    }
}

pub(crate) fn conflict_with_preview(
    code: &str,
    message: &str,
    evaluation: &RedistributionEvaluation,
) -> ExecuteError {
    ExecuteError::Conflict(json!({
        "error": code,
        "message": message,
        "reason": evaluation.reason,
        "preview": evaluation,
    }))
}

pub(crate) fn evaluation_response(
    evaluation: &RedistributionEvaluation,
    task_updated_at: Option<DateTime<Utc>>,
    previewed_at: Option<DateTime<Utc>>,
) -> Response {
    let mut body = match serde_json::to_value(evaluation) {
        Ok(value) => value,
        Err(error) => {
            return internal_error_response(format!("Redistribution encode error: {error}"))
        }
    };
    let preview = body.clone();
    if let Some(object) = body.as_object_mut() {
        object.insert("preview".to_string(), preview);
        object.insert("writes".to_string(), json!(0));
        object.insert("transfers".to_string(), json!(0));
        object.insert("task_updated_at".to_string(), json!(task_updated_at));
        object.insert("previewed_at".to_string(), json!(previewed_at));
        object.insert(
            "blocked_by_task_id".to_string(),
            json!(evaluation.blocked_by_task_id),
        );
    }
    Json(body).into_response()
}

pub(crate) fn load_candidates_for(
    conn: &mut PgConnection,
    branch_id: Uuid,
    snapshot: &TaskSnapshot,
    task: &RedistributionTask,
    branch_tasks: &[TaskSnapshot],
    requested: &[RedistributionCandidateInput],
    now: DateTime<Utc>,
) -> Result<Vec<RedistributionCandidateInput>, String> {
    load_authoritative_candidates(
        conn,
        branch_id,
        snapshot.id,
        task.due_date,
        &task.dependency_assignee_ids,
        branch_tasks,
        requested,
        now,
    )
}

pub(crate) fn automatic_check(
    policy: &RedistributionPolicy,
    stored: Option<&crate::deadline::ReminderPolicy>,
    caller: Uuid,
    now: DateTime<Utc>,
) -> Result<(), ExecuteError> {
    if !policy.automatic_requested() {
        return Ok(());
    }
    match policy.authorized_by {
        Some(authorized) if authorized == caller => {}
        _ => {
            return Err(ExecuteError::Forbidden(
                "Only the authorized lead can run this policy".to_string(),
            ))
        }
    }
    if !policy.is_automatic_authorized(now) {
        return Ok(());
    }
    if let Some(stored) = stored {
        if !stored.permits_transfer() || !stored.is_active_at(now) || stored.approved_by.is_none() {
            return Err(ExecuteError::Conflict(json!({
                "error": "policy_inactive",
                "message": "The automatic handoff policy is paused or no longer authorized"
            })));
        }
        if let Some(lead) = stored.escalation_lead_id {
            if lead != caller {
                return Err(ExecuteError::Forbidden(
                    "Only the authorized lead can run this policy".to_string(),
                ));
            }
        }
    }
    Ok(())
}

pub(crate) fn notify_party_once(
    conn: &mut PgConnection,
    branch_id: Uuid,
    recipient: Uuid,
    task_id: Uuid,
    task_title: &str,
    event_id: Uuid,
    old_owner: bool,
) -> Result<(), String> {
    // A deactivated or cross-branch account must not receive task details,
    // including a former owner whose assignment was removed.
    if crate::task_api::assignee::resolve_assignee(conn, branch_id, recipient).is_err() {
        return Ok(());
    }
    let locale = crate::deadline_delivery::locale_for_user(conn, recipient);
    let title_key = if old_owner {
        "tasks-redistribute-notify-old-title"
    } else {
        "tasks-redistribute-notify-new-title"
    };
    let body_key = if old_owner {
        "tasks-redistribute-notify-old-body"
    } else {
        "tasks-redistribute-notify-new-body"
    };
    let title = botlib::i18n::translate(&locale, title_key, &[]);
    let body = botlib::i18n::translate(&locale, body_key, &[("task", task_title)]);
    let kind = if old_owner {
        "task_redistribution_old"
    } else {
        "task_redistribution_new"
    };
    let resource_id = format!("task:{task_id}:transfer:{event_id}");
    let params = json!({"id": task_id.to_string(), "task_id": task_id.to_string()}).to_string();
    diesel::sql_query(
        "INSERT INTO user_notifications \
         (user_id, org_id, kind, resource_type, resource_id, title, body, \
          deep_app, deep_params, actor_id) \
         VALUES ($1, NULL, $2, 'task_redistribution', $3, $4, $5, 'tasks', $6::jsonb, NULL) \
         ON CONFLICT (user_id, kind, resource_type, resource_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(recipient)
    .bind::<Text, _>(kind)
    .bind::<Text, _>(&resource_id)
    .bind::<Text, _>(&title)
    .bind::<Text, _>(&body)
    .bind::<Text, _>(&params)
    .execute(conn)
    .map_err(|error| format!("Redistribution notification error: {error}"))?;
    Ok(())
}
