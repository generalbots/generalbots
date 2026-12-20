//! #4222 — turn a weekly exception into an assigned recovery task and verify
//! its impact from a subsequent trusted reading.
//!
//! The task reuses Tasks and `entity_links` (a durable `task -> key_result`
//! link plus a `task -> goal` link for the Related panel), carries a return
//! link to the review row, and is idempotent per `idempotency_key`. Completing
//! the task never verifies the outcome: only a trusted check-in after
//! completion that reaches the expected measurable change does.

use super::followup_read::*;
use super::followup_rules::{
    assignee_allowed, expected_direction, fallback_idempotency_key, followup_task_id,
    is_open_task_status, resolve_expected_value, resolve_idempotency_key, BASELINE_PREFIX,
    DIRECTION_PREFIX, EXPECTED_PREFIX, FOLLOWUP_TAG,
};
use super::*;
use axum::http::HeaderMap;
use chrono::{DateTime, NaiveDate};
use diesel::sql_types::{Array, Bool, Date, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Debug, Deserialize)]
pub struct AssignFollowupRequest {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub action: Option<String>,
    pub assignee_id: Uuid,
    #[serde(default)]
    pub due_date: Option<NaiveDate>,
    #[serde(default)]
    pub expected_value: Option<f64>,
    #[serde(default)]
    pub expected_change: Option<String>,
    #[serde(default)]
    pub evidence_note: Option<String>,
    #[serde(default)]
    pub idempotency_key: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub confirmed: bool,
}

#[derive(Debug, Deserialize)]
pub struct ReassignFollowupRequest {
    pub assignee_id: Uuid,
    #[serde(default)]
    pub reason: Option<String>,
}

fn resolve_assignee(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    candidate: Uuid,
) -> Result<(), GoalsError> {
    let org = diesel::sql_query("SELECT org_id FROM branches WHERE id = $1")
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<OrgRow>(conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .map(|row| row.org_id);
    let expected_org = org.unwrap_or(org_id);
    let row = diesel::sql_query(
        "SELECT COALESCE(u.is_active, true) AS is_active, \
                EXISTS (SELECT 1 FROM user_organizations uo WHERE uo.user_id = u.id) AS has_orgs, \
                EXISTS (SELECT 1 FROM user_organizations uo \
                         WHERE uo.user_id = u.id AND uo.org_id = $2) AS in_org, \
                EXISTS (SELECT 1 FROM xrm_contacts c JOIN users u2 ON u2.email = c.email \
                         WHERE u2.id = u.id AND c.branch_id = $3) AS contact_in_branch \
           FROM users u WHERE u.id = $1",
    )
    .bind::<SqlUuid, _>(candidate)
    .bind::<SqlUuid, _>(expected_org)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<AssigneeCheckRow>(conn)
    .optional()
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    let Some(row) = row else {
        return Err(GoalsError::Validation("assignee_unknown".to_string()));
    };
    assignee_allowed(
        row.is_active,
        row.has_orgs,
        row.in_org,
        row.contact_in_branch,
    )
    .map_err(|reason| GoalsError::Validation(reason.to_string()))?;
    Ok(())
}

/// `POST /api/goals/key-results/:id/followups` — assign a recovery task after
/// preview/confirmation. Retrying the same idempotency key returns the one
/// task instead of creating another.
pub async fn assign_followup(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Path(key_result_id): Path<Uuid>,
    Json(body): Json<AssignFollowupRequest>,
) -> Result<Json<Value>, GoalsError> {
    if !body.confirmed {
        return Err(GoalsError::Validation(
            "preview_confirmation_required".to_string(),
        ));
    }
    if let Some(mode) = body
        .mode
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        if !mode.eq_ignore_ascii_case("task") {
            return Err(GoalsError::Validation(
                "unsupported_followup_mode".to_string(),
            ));
        }
    }
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let viewer_ids = viewer_ids(&pool, &user);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let payload = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let task_branch_id = task_branch_for_request(&mut conn, &headers, branch_id);
        let (context, actor) = visible_context(
            &mut conn,
            org_id,
            branch_id,
            key_result_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        if context.archived_at.is_some() {
            return Err(GoalsError::ArchivedReadOnly {
                objective_id: context.objective_id,
            });
        }
        if !can_manage(&actor, &context, &viewer_ids) {
            return Err(GoalsError::Forbidden("followup_not_authorized".to_string()));
        }
        resolve_assignee(&mut conn, org_id, branch_id, body.assignee_id)?;
        let expected = resolve_expected_value(context.target, context.baseline, body.expected_value)
            .map_err(|reason| GoalsError::Validation(reason.to_string()))?;
        let direction = expected_direction(context.baseline, expected);
        let action = body
            .action
            .as_deref()
            .or(body.title.as_deref())
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("Recover key result");
        let action = action.chars().take(200).collect::<String>();
        let key_fallback = fallback_idempotency_key(
            key_result_id,
            body.assignee_id,
            expected,
            body.due_date,
            &action,
            body.expected_change.as_deref(),
        );
        let key_source = resolve_idempotency_key(body.idempotency_key.as_deref(), key_fallback);
        let task_id = followup_task_id(org_id, task_branch_id, key_result_id, &key_source);
        let bot_id = super::alerts_store::bot_for_branch_ids(&mut conn, branch_id);
        let title = format!("Recovery: {action} — {}", context.key_result_title)
            .chars()
            .take(240)
            .collect::<String>();
        let expected_change = body
            .expected_change
            .clone()
            .unwrap_or_else(|| format!("{direction} to {expected}"));
        let return_url = return_link(&context);
        let existing = diesel::sql_query(
            "SELECT id FROM tasks WHERE id = $1 AND branch_id = $2",
        )
            .bind::<SqlUuid, _>(task_id)
            .bind::<SqlUuid, _>(task_branch_id)
            .get_result::<UuidRow>(&mut conn)
            .optional()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        if let Some(existing) = existing {
            return Ok::<_, GoalsError>(json!({
                "task_id": existing.id,
                "created": false,
                "duplicate": true,
                "idempotency_key": key_source,
                "title": title,
                "assignee_id": body.assignee_id,
                "due_date": body.due_date,
                "expected_value": expected,
                "direction": direction,
                "return_link": return_url,
                "verification": {
                    "status": "in_progress",
                    "verified": false,
                    "expected_value": expected,
                    "direction": direction,
                },
            }));
        }
        let description = format!(
            "Recovery follow-up for key result \"{}\" in objective \"{}\".\n\
             Proposed action: {}\nExpected measurable change: {} (baseline {}, current {}, target {}, expected {}){}\n\
             Supporting evidence: {} at {}\nReturn link: {}\nKey result reference: gb://key_result/{}",
            context.key_result_title,
            context.objective_title,
            action,
            expected_change,
            context.baseline,
            context.current,
            context.target,
            expected,
            body.evidence_note
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(|note| format!("\nEvidence note: {note}"))
                .unwrap_or_default(),
            context.last_evidence_source.as_deref().unwrap_or("none"),
            context
                .last_evidence_at
                .map(|at| at.to_rfc3339())
                .unwrap_or_else(|| "never".to_string()),
            return_url,
            key_result_id
        );
        let due_at = body.due_date.and_then(|date| {
            date.and_hms_opt(23, 59, 59)
                .map(|naive| DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
        });
        let due_all_day = body.due_date.is_some();
        let due_timezone = body.due_date.map(|_| "UTC".to_string());
        let tags: Vec<Option<String>> = vec![
            Some("goals".to_string()),
            Some(FOLLOWUP_TAG.to_string()),
            Some(format!("key-result:{key_result_id}")),
            Some(format!("objective:{}", context.objective_id)),
            Some(format!("followup:{task_id}")),
            Some(format!("{EXPECTED_PREFIX}{expected}")),
            Some(format!("{BASELINE_PREFIX}{}", context.baseline)),
            Some(format!("{DIRECTION_PREFIX}{direction}")),
            Some(format!("expected-change:{expected_change}")),
            Some(format!("return:{return_url}")),
        ];
        let result = conn.transaction::<bool, GoalsError, _>(|conn| {
            diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
                .bind::<Text, _>(task_id.to_string())
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;
            let inserted = diesel::sql_query(
                "INSERT INTO tasks \
                    (id, title, description, status, priority, assignee_id, reporter_id, \
                     due_date, due_all_day, due_timezone, due_date_only, original_due_date, \
                     tags, created_at, updated_at, branch_id, stage) \
                 VALUES ($1, $2, $3, 'todo', 'high', \
                         (SELECT id FROM users WHERE id = $4), \
                         (SELECT id FROM users WHERE id = $5), \
                         $6, $7, $8, $9, $10, $11, NOW(), NOW(), $12, 'plan') \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind::<SqlUuid, _>(task_id)
            .bind::<Text, _>(title.as_str())
            .bind::<Text, _>(description.as_str())
            .bind::<SqlUuid, _>(body.assignee_id)
            .bind::<SqlUuid, _>(viewer_id)
            .bind::<Nullable<Timestamptz>, _>(due_at)
            .bind::<Bool, _>(due_all_day)
            .bind::<Nullable<Text>, _>(due_timezone)
            .bind::<Nullable<Date>, _>(body.due_date)
            .bind::<Nullable<Timestamptz>, _>(due_at)
            .bind::<Array<Nullable<Text>>, _>(tags)
            .bind::<SqlUuid, _>(task_branch_id)
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
            if inserted == 0 {
                return Ok(false);
            }
            diesel::sql_query(
                "INSERT INTO entity_links \
                    (org_id, source_kind, source_id, source_title, target_kind, target_id, target_title, created_by) \
                 VALUES ($1, 'task', $2, $3, 'key_result', $4, $5, $6), \
                        ($1, 'task', $2, $3, 'goal', $7, $8, $6) \
                 ON CONFLICT DO NOTHING",
            )
            .bind::<SqlUuid, _>(org_id)
            .bind::<Text, _>(task_id.to_string())
            .bind::<Text, _>(title.as_str())
            .bind::<Text, _>(key_result_id.to_string())
            .bind::<Text, _>(&context.key_result_title)
            .bind::<SqlUuid, _>(viewer_id)
            .bind::<Text, _>(context.objective_id.to_string())
            .bind::<Text, _>(&context.objective_title)
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
            let draft = ActivityDraft::new(
                ActivityContext::new(org_id, bot_id, branch_id, viewer_id),
                OkrActivityType::FollowUpAssigned,
            )
            .objective(context.objective_id)
            .key_result(key_result_id)
            .new_value(json!({
                "task_id": task_id,
                "assignee_id": body.assignee_id,
                "expected_value": expected,
                "direction": direction,
                "due_date": body.due_date,
            }))
            .metadata(json!({
                "task_id": task_id,
                "assignee_id": body.assignee_id,
                "expected_value": expected,
                "expected_change": expected_change,
                "direction": direction,
                "return_link": return_url.clone(),
            }));
            insert_activity(conn, draft)?;
            Ok(true)
        })?;
        Ok::<_, GoalsError>(json!({
            "task_id": task_id,
            "created": result,
            "duplicate": !result,
            "idempotency_key": key_source,
            "title": title,
            "assignee_id": body.assignee_id,
            "due_date": body.due_date,
            "expected_value": expected,
            "direction": direction,
            "return_link": return_url,
            "verification": {
                "status": "in_progress",
                "verified": false,
                "expected_value": expected,
                "direction": direction,
            },
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(payload))
}

/// `POST /api/goals/followups/:task_id/reassign` — reassign an open recovery
/// commitment with an audit entry after checking permissions and assignee
/// eligibility again.
pub async fn reassign_followup(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    Path(task_id): Path<Uuid>,
    Json(body): Json<ReassignFollowupRequest>,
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
        let task_branch_id = task_branch_for_request(&mut conn, &headers, branch_id);
        let row = diesel::sql_query(
            "SELECT t.id, t.title, t.status, t.priority, t.assignee_id, \
                    COALESCE(NULLIF(au.username, ''), au.email) AS assignee_name, \
                    t.due_date, t.due_date_only, t.created_at, t.completed_at, \
                    COALESCE(array_to_json(t.tags), '[]'::json)::text AS tags_json \
               FROM tasks t LEFT JOIN users au ON au.id = t.assignee_id \
              WHERE t.id = $1 AND t.branch_id IN ($2, $3)",
        )
        .bind::<SqlUuid, _>(task_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(task_branch_id)
        .get_result::<TaskRow>(&mut conn)
        .optional()
        .map_err(|error| GoalsError::Database(error.to_string()))?
        .ok_or_else(|| GoalsError::NotFound(task_id.to_string()))?;
        let tags = tags_of(&row);
        if !tags.iter().any(|tag| tag == FOLLOWUP_TAG) {
            return Err(GoalsError::NotFound(task_id.to_string()));
        }
        let key_result_id = tags
            .iter()
            .find_map(|tag| tag.strip_prefix("key-result:"))
            .and_then(|value| value.parse::<Uuid>().ok())
            .ok_or_else(|| GoalsError::NotFound(task_id.to_string()))?;
        let (context, actor) = visible_context(
            &mut conn,
            org_id,
            branch_id,
            key_result_id,
            viewer_id,
            &viewer_ids,
            is_admin,
        )?;
        if context.archived_at.is_some() {
            return Err(GoalsError::ArchivedReadOnly {
                objective_id: context.objective_id,
            });
        }
        if !can_manage(&actor, &context, &viewer_ids) {
            return Err(GoalsError::Forbidden("followup_not_authorized".to_string()));
        }
        if !is_open_task_status(&row.status) {
            return Err(GoalsError::Validation("followup_not_open".to_string()));
        }
        resolve_assignee(&mut conn, org_id, branch_id, body.assignee_id)?;
        let reason = body
            .reason
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| value.chars().take(300).collect::<String>());
        let bot_id = super::alerts_store::bot_for_branch_ids(&mut conn, branch_id);
        conn.transaction::<(), GoalsError, _>(|conn| {
            let updated = diesel::sql_query(
                "UPDATE tasks SET assignee_id = $2, updated_at = NOW() \
                  WHERE id = $1 AND branch_id IN ($3, $4) \
                    AND status NOT IN ('done', 'completed', 'cancelled')",
            )
            .bind::<SqlUuid, _>(task_id)
            .bind::<SqlUuid, _>(body.assignee_id)
            .bind::<SqlUuid, _>(branch_id)
            .bind::<SqlUuid, _>(task_branch_id)
            .execute(conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
            if updated == 0 {
                return Err(GoalsError::Validation("followup_not_open".to_string()));
            }
            let draft = ActivityDraft::new(
                ActivityContext::new(org_id, bot_id, branch_id, viewer_id),
                OkrActivityType::FollowUpReassigned,
            )
            .objective(context.objective_id)
            .key_result(key_result_id)
            .old_value(json!({ "assignee_id": row.assignee_id }))
            .new_value(json!({ "assignee_id": body.assignee_id }))
            .metadata(json!({
                "task_id": task_id,
                "reason": reason,
                "return_link": return_link(&context),
            }));
            insert_activity(conn, draft)
        })?;
        Ok::<_, GoalsError>(json!({
            "task_id": task_id,
            "assignee_id": body.assignee_id,
            "previous_assignee_id": row.assignee_id,
            "reassigned": true,
            "return_link": return_link(&context),
        }))
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;
    Ok(Json(payload))
}
