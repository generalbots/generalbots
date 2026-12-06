//! Objective update and delete (#3221 writes, unit RBAC in #3251).
//!
//! Split from `objective_write.rs` when the organization-unit rules pushed the
//! create path and this one toward the file-size limit. Both write paths keep
//! their `okr_activity_log` row in the same transaction.

use super::activity::{
    insert_activity, objective_activity_value, ActivityContext, ActivityDraft, OkrActivityType,
};
use super::hierarchy::{validate_level_units, HierarchyTarget};
use super::*;

pub async fn update_objective(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(objective_id): Path<Uuid>,
    Json(req): Json<UpdateObjectiveRequest>,
) -> Result<Json<Objective>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);

    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        // #3251 — the caller's unit memberships, read once for the RBAC check.
        let scope = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            actor_id,
            &viewer_ids,
            is_admin,
        )?;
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
            // #3251 — a unit objective is writable by its lead's subtree and an
            // owner-based one by its owner; a company objective by the admin.
            super::org_unit_rules::can_edit_objective(&scope, &objective)?;
            let original_level = HierarchyLevel::from_db(&objective.level);
            let original_department_id = objective.department_id;
            let original_team_id = objective.team_id;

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
                ensure_children_alignment(conn, objective.org_id, objective.branch_id, &child)?;
            }
            // #3251 — the new unit must exist in this workspace; moving the
            // objective to another level/unit needs the lead of the destination
            // subtree (or the company admin), so a lead cannot move an
            // objective out of their own subtree.
            super::org_unit_rules::validate_unit_references(
                &scope.index,
                objective.department_id,
                objective.team_id,
            )?;
            let destination_changed = level != original_level
                || objective.department_id != original_department_id
                || objective.team_id != original_team_id;
            if destination_changed {
                super::org_unit_rules::can_create_objective(
                    &scope,
                    level,
                    objective.department_id,
                    objective.team_id,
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
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|e| GoalsError::Database(e.to_string()))?;
        let scope = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            actor_id,
            &viewer_ids,
            is_admin,
        )?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            let record = okr_objectives::table
                .find(objective_id)
                .filter(okr_objectives::org_id.eq(org_id))
                .filter(okr_objectives::branch_id.eq(branch_id))
                .first::<ObjectiveRecord>(conn)
                .optional()
                .map_err(|e| GoalsError::Database(e.to_string()))?
                .ok_or_else(|| GoalsError::NotFound("Objective not found".to_string()))?;
            // #3251 — deleting follows the same unit RBAC as editing.
            super::org_unit_rules::can_edit_objective(&scope, &record)?;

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
