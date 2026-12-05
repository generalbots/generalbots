//! Objective writes (#3221).
//!
//! Split out of `list_objectives.rs` when the audit trail was wired: every
//! create/update/delete now writes its `okr_activity_log` row inside the same
//! transaction, and a re-parent is recorded twice — once as an objective
//! update and once as `alignment_changed` — so a reader can tell an alignment
//! edge move apart from a title/progress edit.

use super::activity::{
    insert_activity, objective_activity_value, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::hierarchy::{validate_level_units, HierarchyTarget};
use super::*;
use axum::body::Bytes;
use axum::http::{header, HeaderMap};

/// #2032 — the New Objective fragment is a plain HTMX form, so the browser
/// sends `application/x-www-form-urlencoded` while the JS path sends JSON.
/// Accept both instead of rejecting one with 415. Blank form fields are dropped
/// so an empty `<input type="date">` does not fail `NaiveDate`.
fn decode_create_request(
    headers: &HeaderMap,
    body: &Bytes,
) -> Result<CreateObjectiveRequest, GoalsError> {
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.to_ascii_lowercase().contains("json"))
        .unwrap_or(false);

    if is_json {
        return serde_json::from_slice(body)
            .map_err(|error| GoalsError::Validation(format!("invalid JSON body: {error}")));
    }

    let pairs: Vec<(String, String)> = serde_urlencoded::from_bytes(body)
        .map_err(|error| GoalsError::Validation(format!("invalid form body: {error}")))?;
    let mut map = serde_json::Map::new();
    for (key, value) in pairs {
        if value.trim().is_empty() {
            continue;
        }
        map.insert(key, serde_json::Value::String(value));
    }
    serde_json::from_value(serde_json::Value::Object(map))
        .map_err(|error| GoalsError::Validation(format!("invalid objective: {error}")))
}

pub async fn create_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Json<Objective>, GoalsError> {
    let req = decode_create_request(&headers, &body)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let owner_id = req.owner_id.unwrap_or(actor_id);
    let owner_name = Some(user.username.clone());
    let now = Utc::now();

    let tags: Vec<Option<String>> = match req.tags {
        Some(tags) => tags.into_iter().map(Some).collect(),
        None => Vec::new(),
    };

    // #3251 — the level defaults to `individual`; the unit columns must agree
    // with it (a company objective owns no unit, a team objective names both
    // its department and its team).
    let level = match req.level.as_deref() {
        Some(value) => HierarchyLevel::parse(value)?,
        None => HierarchyLevel::Individual,
    };
    let objective_id = Uuid::new_v4();
    validate_level_units(
        level,
        req.department_id,
        req.team_id,
        Some(objective_id),
    )?;

    let bot_id = bot_for_branch(&pool, branch_id);
    let weight = match req.weight {
        Some(weight) if weight > 0.0 => {
            BigDecimal::try_from(f64::from(weight)).unwrap_or_else(|_| BigDecimal::from(1))
        }
        Some(_) => {
            return Err(GoalsError::Validation(
                "objective weight must be greater than zero".to_string(),
            ))
        }
        None => BigDecimal::from(1),
    };
    let new_objective = ObjectiveRecord {
        id: objective_id,
        org_id,
        bot_id,
        owner_id,
        parent_id: req.parent_id,
        title: req.title.clone(),
        description: req.description.clone(),
        period: req.period.clone(),
        period_start: req.period_start,
        period_end: req.period_end,
        status: "draft".to_string(),
        progress: BigDecimal::from(0),
        visibility: req
            .visibility
            .as_ref()
            .map(|v| v.to_str())
            .unwrap_or("team")
            .to_string(),
        weight,
        tags,
        created_at: now,
        updated_at: now,
        branch_id,
        archived_at: None,
        level: level.as_str().to_string(),
        department_id: req.department_id,
        team_id: req.team_id,
    };

    let record = new_objective.clone();
    let child = HierarchyTarget::new(
        objective_id,
        level,
        req.department_id,
        req.team_id,
        owner_id,
    );
    let parent_id = new_objective.parent_id;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            // A parent outside this org/branch, or one that would close an
            // alignment cycle (A → B → A), is rejected before the row exists;
            // #3251 also refuses an illegal cross-level/cross-unit edge.
            if let Some(parent_id) = parent_id {
                ensure_parent_assignment(conn, parent_id, org_id, branch_id, &child)?;
            }
            diesel::insert_into(okr_objectives::table)
                .values(&new_objective)
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, bot_id, branch_id, actor_id),
                    OkrActivityType::ObjectiveCreated,
                )
                .objective(new_objective.id)
                .new_value(objective_activity_value(&new_objective))
                .metadata(serde_json::json!({ "title": new_objective.title })),
            )?;
            Ok(())
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Created objective: {} ({})", record.title, record.id);
    let mut obj = record_to_objective(record);
    obj.owner_name = owner_name;
    Ok(Json(obj))
}

pub async fn update_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
    Json(req): Json<UpdateObjectiveRequest>,
) -> Result<Json<Objective>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<ObjectiveRecord, GoalsError, _>(|conn| {
            let mut objective = okr_objectives::table
                .find(objective_id)
                .filter(okr_objectives::org_id.eq(org_id))
                .filter(okr_objectives::branch_id.eq(branch_id))
                .first::<ObjectiveRecord>(conn)
                .optional()
                .map_err(|e| GoalsError::Database(e.to_string()))?
                .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;

            // #3249 — an archived objective is read-only.
            ensure_writable(objective_id, objective.archived_at)?;

            let before = objective_activity_value(&objective);
            let before_parent = objective.parent_id;

            if let Some(title) = req.title {
                objective.title = title;
            }
            if let Some(description) = req.description {
                objective.description = Some(description);
            }
            if let Some(status) = req.status {
                // #3248 — the lifecycle has an explicit transition table; a
                // closed objective cannot be reopened by a status write.
                validate_transition(ObjectiveStatus::from_label(&objective.status), status)
                    .map_err(|error| GoalsError::InvalidTransition {
                        from: error.from.to_str().to_string(),
                        to: error.to.to_str().to_string(),
                    })?;
                objective.status = canonical(status).to_str().to_string();
            }
            if let Some(visibility) = req.visibility {
                objective.visibility = visibility.to_str().to_string();
            }
            if let Some(period_start) = req.period_start {
                objective.period_start = Some(period_start);
            }
            if let Some(period_end) = req.period_end {
                objective.period_end = Some(period_end);
            }
            if let Some(tags) = req.tags {
                objective.tags = tags.into_iter().map(Some).collect();
            }
            // #3251 — level and unit changes. A level whose units do not agree
            // is refused before anything is written, and an existing alignment
            // edge is re-checked when the child moved level/unit, so an update
            // cannot leave an illegal edge in the tree either.
            let mut hierarchy_changed = false;
            if let Some(level) = req.level.as_deref() {
                objective.level = HierarchyLevel::parse(level)?.as_str().to_string();
                hierarchy_changed = true;
            }
            if let Some(department_id) = req.department_id {
                objective.department_id = department_id;
                hierarchy_changed = true;
            }
            if let Some(team_id) = req.team_id {
                objective.team_id = team_id;
                hierarchy_changed = true;
            }
            let level = HierarchyLevel::from_db(&objective.level);
            validate_level_units(
                level,
                objective.department_id,
                objective.team_id,
                Some(objective_id),
            )?;
            let child = HierarchyTarget::new(
                objective_id,
                level,
                objective.department_id,
                objective.team_id,
                objective.owner_id,
            );

            // Re-parenting is the only way a cycle can enter the tree (the new
            // row of `create_objective` cannot already be an ancestor), so the
            // guard lives here too.
            if let Some(parent_id) = req.parent_id {
                ensure_parent_assignment(
                    conn,
                    parent_id,
                    objective.org_id,
                    objective.branch_id,
                    &child,
                )?;
                objective.parent_id = Some(parent_id);
            } else if hierarchy_changed {
                if let Some(parent_id) = objective.parent_id {
                    ensure_child_alignment(
                        conn,
                        parent_id,
                        objective.org_id,
                        objective.branch_id,
                        &child,
                    )?;
                }
            }
            // The objective may itself be a parent: demoting a company
            // objective to a team cannot keep children the new level does not
            // accept.
            if hierarchy_changed {
                ensure_children_alignment(
                    conn,
                    objective.org_id,
                    objective.branch_id,
                    &child,
                )?;
            }
            if let Some(weight) = req.weight {
                if weight <= 0.0 {
                    return Err(GoalsError::Validation(
                        "objective weight must be greater than zero".to_string(),
                    ));
                }
                objective.weight =
                    BigDecimal::try_from(f64::from(weight)).unwrap_or_else(|_| BigDecimal::from(1));
            }
            if let Some(progress) = req.progress {
                if !(0.0..=100.0).contains(&progress) {
                    return Err(GoalsError::Validation(
                        "objective progress must be between 0 and 100".to_string(),
                    ));
                }
                objective.progress = BigDecimal::try_from(f64::from(progress))
                    .unwrap_or_else(|_| BigDecimal::from(0));
            }
            objective.updated_at = Utc::now();

            diesel::update(okr_objectives::table.find(objective_id))
                .set(&objective)
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            let context = ActivityContext::new(org_id, objective.bot_id, branch_id, actor_id);
            insert_activity(
                conn,
                ActivityDraft::new(context, OkrActivityType::ObjectiveUpdated)
                    .objective(objective_id)
                    .old_value(before)
                    .new_value(objective_activity_value(&objective)),
            )?;
            if before_parent != objective.parent_id {
                insert_activity(
                    conn,
                    ActivityDraft::new(context, OkrActivityType::AlignmentChanged)
                        .objective(objective_id)
                        .old_value(serde_json::json!({ "parent_id": before_parent }))
                        .new_value(serde_json::json!({ "parent_id": objective.parent_id })),
                )?;
            }

            Ok(objective)
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Updated objective: {} ({})", result.title, result.id);
    Ok(Json(record_to_objective(result)))
}

pub async fn delete_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            let record = okr_objectives::table
                .find(objective_id)
                .filter(okr_objectives::org_id.eq(org_id))
                .filter(okr_objectives::branch_id.eq(branch_id))
                .first::<ObjectiveRecord>(conn)
                .optional()
                .map_err(|e| GoalsError::Database(e.to_string()))?
                .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;

            diesel::delete(okr_objectives::table.find(objective_id))
                .execute(conn)
                .map_err(|e| GoalsError::Database(e.to_string()))?;

            // `okr_activity_log.objective_id` cascades with the objective, so
            // the delete row points at nothing and keeps the id in metadata —
            // otherwise it would be erased together with the entity it records.
            insert_activity(
                conn,
                ActivityDraft::new(
                    ActivityContext::new(org_id, record.bot_id, branch_id, actor_id),
                    OkrActivityType::ObjectiveDeleted,
                )
                .old_value(objective_activity_value(&record))
                .metadata(serde_json::json!({
                    "objective_id": record.id,
                    "title": record.title,
                })),
            )?;
            Ok(())
        })
    })
    .await
    .map_err(|e| GoalsError::Database(e.to_string()))??;

    info!("Deleted objective: {objective_id}");
    Ok(Json(serde_json::json!({ "success": true })))
}
