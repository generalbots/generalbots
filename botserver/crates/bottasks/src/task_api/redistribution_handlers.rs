//! Revision-checked redistribution execute endpoint (#4311). Preview re-reads
//! the same facts inside one branch advisory-lock transaction before changing
//! only `tasks.assignee_id`, records the decision and notifies both parties
//! once. Replaying the same request id returns the stored result.

use axum::{
    extract::{rejection::JsonRejection, Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Json, Response},
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::deadline_store::{
    list_policies_for_task, load_policy_for_task, load_task, reconcile_task_reminders,
    record_event, suppress_pending_jobs,
};
use crate::state::TasksState;
use crate::task_api::assignee;
use crate::task_api::handlers::{internal_error_response, resolve_branch};
use crate::task_api::redistribution::{
    evaluate_redistribution, RedistributionCandidateInput, RedistributionPolicy,
};
use crate::task_api::redistribution_candidates::{
    build_task, load_branch_tasks, load_last_owner_response, moved_in_window, recent_owners,
};
use crate::task_api::redistribution_support::{
    automatic_check, conflict_with_preview, execute_error_response, load_candidates_for,
    notify_party_once, rejection_response, validate_candidate_hints, ExecuteError,
    StoredResultRow, UpdatedAtRow,
};
use crate::task_api::viewer::viewer_user_id;

pub use super::redistribution_preview::{
    handle_redistribution_preview, RedistributionPreviewRequest,
};

#[derive(Debug, serde::Deserialize)]
pub struct RedistributionExecuteRequest {
    #[serde(default)]
    pub policy: RedistributionPolicy,
    #[serde(default)]
    pub candidates: Vec<RedistributionCandidateInput>,
    #[serde(default)]
    pub expected_updated_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub backup_id: Option<Uuid>,
    #[serde(default, alias = "approval")]
    pub approved: bool,
    #[serde(default)]
    pub request_id: Option<String>,
    #[serde(default)]
    pub decision: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub previewed_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub expected_last_owner_response_at: Option<DateTime<Utc>>,
}

pub async fn handle_redistribution_execute(
    State(state): State<Arc<TasksState>>,
    headers: HeaderMap,
    Path(task_id): Path<String>,
    payload: Result<Json<RedistributionExecuteRequest>, JsonRejection>,
) -> Response {
    let task_id = match task_id.parse::<Uuid>() {
        Ok(id) => id,
        Err(_) => {
            return super::redistribution_support::error_response(
                StatusCode::BAD_REQUEST,
                "bad_request",
                "Invalid task ID",
            )
        }
    };
    let payload = match payload {
        Ok(Json(payload)) => payload,
        Err(rejection) => return rejection_response(rejection),
    };
    if let Err(response) = validate_candidate_hints(&payload.candidates) {
        return response;
    }
    let branch_id = resolve_branch(&state, &headers);
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => return internal_error_response(format!("Pool error: {error}")),
    };
    let Some(caller) = viewer_user_id(&mut conn, &headers) else {
        return execute_error_response(ExecuteError::Unauthorized(
            "Sign in to approve a transfer".to_string(),
        ));
    };
    let expected = match payload.expected_updated_at {
        Some(expected) => expected,
        None => {
            return execute_error_response(ExecuteError::BadRequest(
                "expected_updated_at is required".to_string(),
            ))
        }
    };
    let request_id = payload
        .request_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from);
    let decision = payload
        .decision
        .as_deref()
        .unwrap_or("accept")
        .trim()
        .to_ascii_lowercase();
    if !matches!(decision.as_str(), "accept" | "move" | "approve" | "defer" | "reject") {
        return execute_error_response(ExecuteError::BadRequest(
            "decision must be accept, defer or reject".to_string(),
        ));
    }

    let result = conn.transaction::<Value, ExecuteError, _>(|conn| {
        diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind::<Text, _>(branch_id.to_string())
            .execute(conn)
            .map_err(|error| ExecuteError::Database(format!("lock error: {error}")))?;

        if let Some(request_id) = request_id.as_deref() {
            let stored = diesel::sql_query(
                "SELECT result::text AS result FROM task_redistribution_events \
                  WHERE branch_id = $1 AND request_id = $2",
            )
            .bind::<SqlUuid, _>(branch_id)
            .bind::<Text, _>(request_id)
            .get_result::<StoredResultRow>(conn)
            .optional()
            .map_err(|error| ExecuteError::Database(format!("idempotency lookup: {error}")))?;
            if let Some(stored) = stored {
                if let Some(text) = stored.result {
                    if let Ok(mut value) = serde_json::from_str::<Value>(&text) {
                        if let Some(object) = value.as_object_mut() {
                            object.insert("deduped".to_string(), json!(true));
                        }
                        return Ok(value);
                    }
                }
                return Err(ExecuteError::Conflict(json!({
                    "error": "conflict",
                    "message": "This redistribution request was already processed"
                })));
            }
        }

        let branch_tasks =
            load_branch_tasks(conn, branch_id).map_err(ExecuteError::Database)?;
        let snapshot = branch_tasks
            .iter()
            .find(|row| row.id == task_id)
            .cloned()
            .ok_or(ExecuteError::NotFound)?;
        if snapshot.updated_at != Some(expected) {
            return Err(ExecuteError::Conflict(json!({
                "error": "conflict",
                "message": "Task changed since preview; refresh before moving it",
                "current_updated_at": snapshot.updated_at
            })));
        }
        let current_task = match load_task(conn, task_id, branch_id) {
            Ok(Some(task)) => task,
            Ok(None) => return Err(ExecuteError::NotFound),
            Err(error) => return Err(ExecuteError::Database(error)),
        };
        let last_response =
            load_last_owner_response(conn, task_id).map_err(ExecuteError::Database)?;
        let owners = recent_owners(conn, task_id).map_err(ExecuteError::Database)?;
        let task = build_task(&snapshot, &branch_tasks, last_response);
        let now = Utc::now();
        let mut policy = payload.policy.clone();
        policy.moves_in_window = moved_in_window(conn, task_id, now, policy.cooldown_days)
            .map_err(ExecuteError::Database)?;
        let stored_policy = match list_policies_for_task(conn, task_id, branch_id)
            .map_err(ExecuteError::Database)?
            .into_iter()
            .next()
        {
            Some(policy) => Some(policy),
            None => load_policy_for_task(conn, &current_task).map_err(ExecuteError::Database)?,
        };
        automatic_check(&policy, stored_policy.as_ref(), caller, now)?;
        let candidates = load_candidates_for(
            conn,
            branch_id,
            &snapshot,
            &task,
            &branch_tasks,
            &payload.candidates,
            now,
        )
        .map_err(ExecuteError::Database)?;
        let evaluation = evaluate_redistribution(&task, &candidates, &policy, &owners, now);
        let event_id = Uuid::new_v4();
        let request_key = request_id
            .clone()
            .unwrap_or_else(|| format!("auto-{event_id}"));

        if decision == "defer" || decision == "reject" {
            let outcome = if decision == "defer" { "deferred" } else { "rejected" };
            let reason = payload.reason.clone().unwrap_or_else(|| evaluation.reason.clone());
            let response = json!({
                "success": true,
                "deduped": false,
                "event_id": event_id,
                "request_id": &request_key,
                "task_id": task_id,
                "decision": outcome,
                "reason": &reason,
                "preview": &evaluation,
            });
            let policy_json = serde_json::to_string(&policy)
                .map_err(|error| ExecuteError::Database(format!("policy serialize: {error}")))?;
            let result_json = serde_json::to_string(&response)
                .map_err(|error| ExecuteError::Database(format!("result serialize: {error}")))?;
            record_event(
                conn,
                branch_id,
                task_id,
                Some(caller),
                if decision == "defer" {
                    "redistribution_deferred"
                } else {
                    "redistribution_rejected"
                },
                json!({"reason": &reason, "request_id": &request_key, "preview": &evaluation}),
            )
            .map_err(ExecuteError::Database)?;
            diesel::sql_query(
                "INSERT INTO task_redistribution_events \
                  (id, branch_id, task_id, request_id, actor_id, from_assignee_id, \
                   to_assignee_id, decision, reason, policy, result, created_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, NULL, $7, $8, $9::jsonb, $10::jsonb, NOW())",
            )
            .bind::<SqlUuid, _>(event_id)
            .bind::<SqlUuid, _>(branch_id)
            .bind::<SqlUuid, _>(task_id)
            .bind::<Text, _>(&request_key)
            .bind::<Nullable<SqlUuid>, _>(Some(caller))
            .bind::<Nullable<SqlUuid>, _>(snapshot.assignee_id)
            .bind::<Text, _>(outcome)
            .bind::<Text, _>(&reason)
            .bind::<Text, _>(&policy_json)
            .bind::<Text, _>(&result_json)
            .execute(conn)
            .map_err(|error| ExecuteError::Database(format!("event insert: {error}")))?;
            return Ok(response);
        }

        if let Some(previewed_at) = payload.previewed_at {
            if task
                .last_owner_response_at
                .is_some_and(|answered| answered > previewed_at)
            {
                return Err(conflict_with_preview(
                    "owner_replied",
                    "The owner replied after this preview; refresh before moving the task",
                    &evaluation,
                ));
            }
        }
        if let Some(expected_response) = payload.expected_last_owner_response_at {
            if task.last_owner_response_at != Some(expected_response) {
                return Err(conflict_with_preview(
                    "owner_replied",
                    "The owner reply state changed; refresh before moving the task",
                    &evaluation,
                ));
            }
        }
        let automatic = evaluation.action == "automatic";
        let allowed = automatic || (evaluation.action == "propose" && payload.approved);
        if !allowed {
            let message = if evaluation.action == "blocked" {
                "Move is blocked by the current task state or capacity"
            } else {
                "Move requires approval or is blocked"
            };
            return Err(conflict_with_preview("stale_or_blocked", message, &evaluation));
        }
        let proposed = evaluation.proposed_assignee_id;
        let requested_backup = payload.backup_id;
        if automatic && requested_backup.is_some() && requested_backup != proposed {
            return Err(ExecuteError::BadRequest(
                "Only the proposed backup can be selected for automatic handoff".to_string(),
            ));
        }
        let to_assignee = match requested_backup.or(proposed) {
            Some(id) => id,
            None => {
                return Err(conflict_with_preview(
                    "stale_or_blocked",
                    "No feasible backup owner",
                    &evaluation,
                ))
            }
        };
        if !evaluation
            .eligible
            .iter()
            .any(|candidate| candidate.user_id == to_assignee)
        {
            let reason = evaluation
                .candidates
                .iter()
                .find(|candidate| candidate.user_id == to_assignee)
                .and_then(|candidate| candidate.reason.clone())
                .unwrap_or_else(|| "insufficient_capacity".to_string());
            return Err(conflict_with_preview(
                "backup_ineligible",
                &format!("Selected backup is not eligible: {reason}"),
                &evaluation,
            ));
        }
        if let Err(rejection) = assignee::resolve_assignee(conn, branch_id, to_assignee) {
            return Err(ExecuteError::BadRequest(rejection.message().to_string()));
        }

        let old_owner = snapshot.assignee_id;
        let changed = diesel::sql_query(
            "UPDATE tasks SET assignee_id = $1, updated_at = NOW() \
              WHERE id = $2 AND branch_id = $3 AND updated_at = $4",
        )
        .bind::<SqlUuid, _>(to_assignee)
        .bind::<SqlUuid, _>(task_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<Timestamptz, _>(expected)
        .execute(conn)
        .map_err(|error| ExecuteError::Database(format!("update error: {error}")))?;
        if changed != 1 {
            return Err(ExecuteError::Conflict(json!({
                "error": "conflict",
                "message": "Task changed while saving the transfer"
            })));
        }
        let updated_at = diesel::sql_query(
            "SELECT updated_at FROM tasks WHERE id = $1 AND branch_id = $2",
        )
        .bind::<SqlUuid, _>(task_id)
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<UpdatedAtRow>(conn)
        .map_err(|error| ExecuteError::Database(format!("read back error: {error}")))?
        .updated_at;
        suppress_pending_jobs(conn, branch_id, task_id, "owner_changed", Some(caller))
            .map_err(ExecuteError::Database)?;
        if let Some(updated) =
            load_task(conn, task_id, branch_id).map_err(ExecuteError::Database)?
        {
            reconcile_task_reminders(conn, &updated).map_err(ExecuteError::Database)?;
        }
        if let Some(previous_owner) = old_owner {
            notify_party_once(
                conn,
                branch_id,
                previous_owner,
                task_id,
                &current_task.title,
                event_id,
                true,
            )
            .map_err(ExecuteError::Database)?;
        }
        notify_party_once(
            conn,
            branch_id,
            to_assignee,
            task_id,
            &current_task.title,
            event_id,
            false,
        )
        .map_err(ExecuteError::Database)?;
        record_event(
            conn,
            branch_id,
            task_id,
            Some(caller),
            "transfer_executed",
            json!({
                "from": old_owner,
                "to": to_assignee,
                "approved_by": caller,
                "automatic": automatic,
                "reason": &evaluation.reason,
                "preview": &evaluation,
            }),
        )
        .map_err(ExecuteError::Database)?;
        let response = json!({
            "success": true,
            "deduped": false,
            "event_id": event_id,
            "request_id": &request_key,
            "task_id": task_id,
            "from_assignee_id": old_owner,
            "to_assignee_id": to_assignee,
            "from": old_owner,
            "to": to_assignee,
            "decision": "moved",
            "reason": &evaluation.reason,
            "approved_by": caller,
            "automatic": automatic,
            "updated_at": updated_at,
            "remaining_hours": evaluation.remaining_hours,
            "capacity_before": evaluation.capacity_before,
            "capacity_after": evaluation.capacity_after,
            "preview": &evaluation,
        });
        let policy_json = serde_json::to_string(&policy)
            .map_err(|error| ExecuteError::Database(format!("policy serialize: {error}")))?;
        let result_json = serde_json::to_string(&response)
            .map_err(|error| ExecuteError::Database(format!("result serialize: {error}")))?;
        diesel::sql_query(
            "INSERT INTO task_redistribution_events \
              (id, branch_id, task_id, request_id, actor_id, from_assignee_id, \
               to_assignee_id, decision, reason, policy, result, created_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'moved', $8, $9::jsonb, $10::jsonb, NOW())",
        )
        .bind::<SqlUuid, _>(event_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(task_id)
        .bind::<Text, _>(&request_key)
        .bind::<Nullable<SqlUuid>, _>(Some(caller))
        .bind::<Nullable<SqlUuid>, _>(old_owner)
        .bind::<Nullable<SqlUuid>, _>(Some(to_assignee))
        .bind::<Text, _>(&evaluation.reason)
        .bind::<Text, _>(&policy_json)
        .bind::<Text, _>(&result_json)
        .execute(conn)
        .map_err(|error| ExecuteError::Database(format!("event insert: {error}")))?;
        Ok(response)
    });

    match result {
        Ok(value) => Json(value).into_response(),
        Err(error) => execute_error_response(error),
    }
}
