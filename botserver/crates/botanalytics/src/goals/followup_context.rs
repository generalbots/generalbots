//! #4222 — turn a weekly exception into an assigned recovery task and verify
//! its impact from a subsequent trusted reading.
//!
//! The task reuses Tasks and `entity_links` (a durable `task -> key_result`
//! link plus a `task -> goal` link for the Related panel), carries a return
//! link to the review row, and is idempotent per `idempotency_key`. Completing
//! the task never verifies the outcome: only a trusted check-in after
//! completion that reaches the expected measurable change does.

use super::followup_read::*;
use super::followup_rules::{parse_tag_value, FOLLOWUP_TAG};
use super::*;
use axum::http::HeaderMap;
use serde_json::{json, Value};
/// `GET /api/goals/key-results/:id/review-context` — everything the review
/// detail needs: facts, evidence, existing tasks, actual approvals and
/// follow-up verification.
pub async fn get_review_context(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Path(key_result_id): Path<Uuid>,
) -> Result<Json<Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let payload = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let (context, actor) = visible_context(
            &mut conn,
            org_id,
            branch_id,
            key_result_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        let readings = load_readings(&mut conn, key_result_id)?;
        let task_branch_id = task_branch_for_request(&mut conn, &headers, branch_id);
        let tasks = load_tasks(&mut conn, task_branch_id, branch_id, key_result_id)?;
        let approvals = load_approvals(&mut conn, key_result_id)?;
        let can_manage = can_manage(&actor, &context, &viewer_ids);
        let assignees = if can_manage {
            eligible_assignees(&mut conn, org_id)?
        } else {
            Vec::new()
        };
        let mut work = Vec::new();
        let mut followups = Vec::new();
        for task in &tasks {
            let tags = tags_of(task);
            let is_followup = tags.iter().any(|tag| tag == FOLLOWUP_TAG);
            let overdue = task.due_date.is_some_and(|due| due < Utc::now())
                && super::followup_rules::is_open_task_status(&task.status);
            let mut value = json!({
                "id": task.id,
                "title": task.title,
                "status": task.status,
                "priority": task.priority,
                "assignee_id": task.assignee_id,
                "assignee_name": task.assignee_name,
                "due_date": task.due_date,
                "due_date_only": task.due_date_only,
                "created_at": task.created_at,
                "completed_at": task.completed_at,
                "overdue": overdue,
                "blocked": task.status == "blocked",
                "is_followup": is_followup,
                "is_approval": false,
                "tags": tags.clone(),
            });
            if is_followup {
                value["verification"] = verification_for_task(task, &tags, &readings.iter().map(|entry| CheckInRow {
                    id: entry.id,
                    value: entry.value,
                    source: entry.source.clone(),
                    created_at: entry.created_at,
                }).collect::<Vec<_>>());
                value["expected_change"] = json!(parse_tag_value(&tags, "expected-change:"));
                value["return_link"] = json!(return_link(&context));
                followups.push(value.clone());
            }
            if super::followup_rules::is_open_task_status(&task.status) {
                work.push(value);
            }
        }
        let trend = match readings.as_slice() {
            [latest, previous, ..] => Some(latest.value - previous.value),
            _ => None,
        };
        let approvals_json: Vec<Value> = approvals
            .iter()
            .map(|entry| json!({
                "kind": "outcome",
                "run_id": entry.run_id,
                "slot": entry.slot,
                "value": entry.value,
                "output": entry.output,
                "measured_at": entry.finished_at,
                "awaiting_review": true,
            }))
            .collect();
        Ok::<_, GoalsError>(json!({
            "key_result": {
                "id": context.key_result_id,
                "title": context.key_result_title,
                "objective_id": context.objective_id,
                "objective_title": context.objective_title,
                "period": context.period,
                "owner_id": context.key_result_owner,
                "owner_name": context.owner_name,
                "unit": context.unit,
                "baseline": context.baseline,
                "current": context.current,
                "target": context.target,
                "trend": trend,
                "status": context.kr_status,
                "due_date": context.due_date,
                "last_evidence_at": context.last_evidence_at,
                "last_evidence_source": context.last_evidence_source,
                "previous_value": context.previous_value,
            },
            "evidence": readings.iter().take(10).map(|entry| json!({
                "id": entry.id,
                "value": entry.value,
                "source": entry.source,
                "created_at": entry.created_at,
            })).collect::<Vec<_>>(),
            "existing_tasks": work.clone(),
            "work_in_progress": work,
            "approvals": approvals_json,
            "followups": followups,
            "assignees": assignees.iter().map(|entry| json!({
                "id": entry.id,
                "name": entry.name,
            })).collect::<Vec<_>>(),
            "can_manage": can_manage,
            "return_link": return_link(&context),
            "current_user_id": viewer_id,
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(payload))
}

