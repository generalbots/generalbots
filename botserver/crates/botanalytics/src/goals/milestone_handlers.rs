//! #4270 — milestone link picker, preview and unlink endpoints.

use super::milestone_api_types::{MilestoneError, MilestoneLinkBody, MilestoneQuery};
use super::milestone_model::{self as model};
use super::milestone_service as service;
use super::milestone_snapshot::{self as snapshot, apply_tracking_change, build_snapshot};
use super::milestone_store::{self as store};
use super::*;

fn requested_milestones(body: &MilestoneLinkBody) -> Vec<Uuid> {
    let mut ids = body.milestone_ids.clone().unwrap_or_default();
    if let Some(id) = body.milestone_id {
        ids.push(id);
    }
    let mut seen = std::collections::HashSet::new();
    ids.into_iter().filter(|id| seen.insert(*id)).collect()
}

fn link_metadata(
    project_id: Uuid,
    link_id: Uuid,
    milestone_id: Uuid,
    mode: MeasurementMode,
) -> serde_json::Value {
    serde_json::json!({
        "link_id": link_id,
        "project_id": project_id,
        "milestone_id": milestone_id,
        "measurement_mode": mode.as_str(),
    })
}

/// `GET /api/goals/key-results/:id/milestones` — links, gate states, preview.
pub async fn get_milestone_links(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
    Query(query): Query<MilestoneQuery>,
) -> Result<Json<MilestoneLinksResponse>, MilestoneError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_org = service::actor_org(&user);
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let project_filter = query.project_id;
    let response = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let scope = service::require_readable(
            &mut conn,
            org_id,
            branch_id,
            user_id,
            is_admin,
            key_result_id,
        )?;
        build_snapshot(
            &mut conn,
            org_id,
            branch_id,
            actor_org,
            is_admin,
            &scope,
            project_filter,
        )
    })
    .await
    .map_err(|error| MilestoneError::Goals(GoalsError::Database(error.to_string())))??;
    Ok(Json(response))
}

/// `POST /api/goals/key-results/:id/milestones` — link one or more milestones
/// and optionally choose accepted/committed measurement.
pub async fn link_milestones(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(key_result_id): Path<Uuid>,
    Json(body): Json<MilestoneLinkBody>,
) -> Result<Json<MilestoneLinksResponse>, MilestoneError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_org = service::actor_org(&user);
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let response = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let project_id = body
            .project_id
            .ok_or_else(|| MilestoneError::validation("project_required"))?;
        let milestone_ids = requested_milestones(&body);
        if milestone_ids.is_empty() {
            return Err(MilestoneError::validation("milestone_required"));
        }
        if milestone_ids.len() > 100 {
            return Err(MilestoneError::validation("too_many_milestones"));
        }
        let criteria = service::normalize_optional_text(body.acceptance_criteria.as_deref(), 2_000);
        let note_ref = service::normalize_optional_text(body.evidence_ref.as_deref(), 1_000);
        conn.transaction::<MilestoneLinksResponse, MilestoneError, _>(|conn| {
            let scope = service::require_readable(
                conn,
                org_id,
                branch_id,
                user_id,
                is_admin,
                key_result_id,
            )?;
            let project = service::require_project(
                conn,
                org_id,
                actor_org,
                is_admin,
                project_id,
            )?;
            service::require_manageable(
                conn,
                org_id,
                branch_id,
                user_id,
                is_admin,
                &scope,
                Some(&project),
            )?;
            service::check_project_revision(&project, body.project_revision)?;
            let existing = store::load_links_for_kr(
                conn,
                org_id,
                branch_id,
                key_result_id,
                Some(project_id),
            )?;
            let fallback_mode = existing
                .first()
                .and_then(|link| MeasurementMode::parse(&link.measurement_mode))
                .unwrap_or_default();
            let mode = service::parse_measurement_mode(
                body.measurement_mode.as_deref(),
                fallback_mode,
            )?;
            service::check_measurement_conflicts(
                conn,
                org_id,
                branch_id,
                &scope,
                mode,
                Some(project.revision),
            )?;
            let mut resolved = Vec::with_capacity(milestone_ids.len());
            for milestone_id in &milestone_ids {
                let task = project
                    .tasks
                    .iter()
                    .find(|task| model::task_id(task) == Some(*milestone_id))
                    .ok_or_else(|| MilestoneError::validation("milestone_not_found"))?;
                if !model::is_milestone_task(task) {
                    return Err(MilestoneError::validation("not_a_milestone"));
                }
                resolved.push((*milestone_id, model::task_source_uid(task)));
            }
            store::set_measurement_mode_for_kr(
                conn,
                org_id,
                branch_id,
                key_result_id,
                mode,
                criteria.as_deref(),
                body.approver_id,
            )?;
            for (milestone_id, source_uid) in &resolved {
                let link = store::upsert_link(
                    conn,
                    org_id,
                    branch_id,
                    scope.bot_id,
                    key_result_id,
                    project_id,
                    *milestone_id,
                    *source_uid,
                    mode,
                    criteria.as_deref(),
                    body.approver_id,
                    user_id,
                )?;
                let mut metadata =
                    link_metadata(project_id, link.id, *milestone_id, mode);
                if let Some(text) = &note_ref {
                    if let Some(object) = metadata.as_object_mut() {
                        object.insert(
                            "evidence_ref".to_string(),
                            serde_json::Value::String(text.clone()),
                        );
                    }
                }
                service::record_link_activity(
                    conn,
                    org_id,
                    branch_id,
                    scope.bot_id,
                    user_id,
                    scope.objective_id,
                    key_result_id,
                    OkrActivityType::MilestoneLinked,
                    metadata,
                )?;
            }
            let mut snapshot = build_snapshot(
                conn,
                org_id,
                branch_id,
                actor_org,
                is_admin,
                &scope,
                Some(project_id),
            )?;
            if mode.changes_tracking()
                && snapshot.preview.would_change
                && snapshot.preview.conflicts.is_empty()
            {
                let marker = snapshot::generated_marker(
                    &format!("mode:{}:{}", key_result_id, mode.as_str()),
                    project_id,
                );
                if apply_tracking_change(
                    conn,
                    org_id,
                    branch_id,
                    user_id,
                    &scope,
                    &snapshot,
                    &marker,
                )?
                .is_some()
                {
                    if let Some(fresh) =
                        store::load_kr_scope(conn, org_id, branch_id, key_result_id)?
                    {
                        snapshot = build_snapshot(
                            conn,
                            org_id,
                            branch_id,
                            actor_org,
                            is_admin,
                            &fresh,
                            Some(project_id),
                        )?;
                    }
                }
            }
            Ok(snapshot)
        })
    })
    .await
    .map_err(|error| MilestoneError::Goals(GoalsError::Database(error.to_string())))??;
    Ok(Json(response))
}

/// `DELETE /api/goals/key-results/:id/milestones/:link_id` — unlink one
/// milestone. The link is deactivated, never hard-deleted, so the event
/// history and prior sign-offs stay auditable.
pub async fn unlink_milestone(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path((key_result_id, link_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<MilestoneLinksResponse>, MilestoneError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let actor_org = service::actor_org(&user);
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let response = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        conn.transaction::<MilestoneLinksResponse, MilestoneError, _>(|conn| {
            let scope = service::require_readable(
                conn,
                org_id,
                branch_id,
                user_id,
                is_admin,
                key_result_id,
            )?;
            let link = store::load_link(conn, org_id, branch_id, link_id)?
                .filter(|link| link.key_result_id == key_result_id)
                .ok_or_else(|| MilestoneError::not_found("milestone_link_not_found"))?;
            let mut projects = snapshot::load_project_map(
                conn,
                org_id,
                actor_org,
                is_admin,
                &[link.project_id],
            )?;
            let project = projects.remove(&link.project_id);
            service::require_manageable(
                conn,
                org_id,
                branch_id,
                user_id,
                is_admin,
                &scope,
                project.as_ref(),
            )?;
            let affected = store::soft_delete_link(
                conn,
                org_id,
                branch_id,
                key_result_id,
                link_id,
            )?;
            if affected == 0 {
                return Err(MilestoneError::not_found("milestone_link_not_found"));
            }
            service::record_link_activity(
                conn,
                org_id,
                branch_id,
                scope.bot_id,
                user_id,
                scope.objective_id,
                key_result_id,
                OkrActivityType::MilestoneUnlinked,
                serde_json::json!({
                    "link_id": link_id,
                    "project_id": link.project_id,
                    "milestone_id": link.milestone_id,
                }),
            )?;
            let mut snapshot = build_snapshot(
                conn,
                org_id,
                branch_id,
                actor_org,
                is_admin,
                &scope,
                Some(link.project_id),
            )?;
            if snapshot.preview.tracks_key_result
                && snapshot.preview.would_change
                && snapshot.preview.conflicts.is_empty()
            {
                let marker = snapshot::generated_marker(
                    &format!("unlink:{}", key_result_id),
                    link_id,
                );
                if apply_tracking_change(
                    conn,
                    org_id,
                    branch_id,
                    user_id,
                    &scope,
                    &snapshot,
                    &marker,
                )?
                .is_some()
                {
                    if let Some(fresh) =
                        store::load_kr_scope(conn, org_id, branch_id, key_result_id)?
                    {
                        snapshot = build_snapshot(
                            conn,
                            org_id,
                            branch_id,
                            actor_org,
                            is_admin,
                            &fresh,
                            Some(link.project_id),
                        )?;
                    }
                }
            }
            Ok(snapshot)
        })
    })
    .await
    .map_err(|error| MilestoneError::Goals(GoalsError::Database(error.to_string())))??;
    Ok(Json(response))
}
