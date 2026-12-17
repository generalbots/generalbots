//! #4270 — the read-only milestone preview endpoint.
//!
//! Preview accepts the same committed revision, selection, measurement mode,
//! criteria and approver as the real link request, but writes nothing.

use super::milestone_api_types::{MilestoneError, MilestoneLinkBody};
use super::milestone_model::{self as model};
use super::milestone_service as service;
use super::milestone_snapshot::build_snapshot;
use super::milestone_store::{self as store};
use super::*;

/// `POST /api/goals/key-results/:id/milestones/preview`.
pub async fn preview_milestone_links(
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
        let scope = service::require_readable(
            &mut conn,
            org_id,
            branch_id,
            user_id,
            is_admin,
            key_result_id,
        )?;
        let project_filter = body.project_id;
        let mut response = build_snapshot(
            &mut conn,
            org_id,
            branch_id,
            actor_org,
            is_admin,
            &scope,
            project_filter,
        )?;
        let mode = service::parse_measurement_mode(
            body.measurement_mode.as_deref(),
            response.measurement_mode,
        )?;
        let mut gates: Vec<model::GateSnapshot> = Vec::new();
        let mut preview_revision = response.project_revision;
        let mut selected_ids = body.milestone_ids.clone().unwrap_or_default();
        if let Some(id) = body.milestone_id {
            selected_ids.push(id);
        }
        let mut seen = std::collections::HashSet::new();
        let selected_ids: Vec<Uuid> = selected_ids
            .into_iter()
            .filter(|id| seen.insert(*id))
            .collect();
        let selected = if selected_ids.is_empty() {
            None
        } else {
            Some(selected_ids)
        };
        if let (Some(ids), Some(project_id)) = (selected, project_filter) {
            let project = service::require_project(
                &mut conn,
                org_id,
                actor_org,
                is_admin,
                project_id,
            )?;
            service::check_project_revision(&project, body.project_revision)?;
            preview_revision = Some(project.revision);
            for milestone_id in ids {
                let Some(task) = project
                    .tasks
                    .iter()
                    .find(|task| model::task_id(task) == Some(milestone_id))
                else {
                    return Err(MilestoneError::validation("milestone_not_found"));
                };
                if !model::is_milestone_task(task) {
                    return Err(MilestoneError::validation("not_a_milestone"));
                }
                let link = response
                    .links
                    .iter()
                    .find(|link| {
                        link.milestone_id == milestone_id
                            || link.resolved_milestone_id == Some(milestone_id)
                    });
                let latest_type = link.and_then(|link| {
                    response
                        .events
                        .iter()
                        .find(|event| event.link_id == link.id)
                        .map(|event| event.event_type)
                });
                let state = model::gate_state(Some(task), latest_type);
                let committed = model::latest_approved_baseline_finish(
                    &project,
                    milestone_id,
                    task.wbs.as_deref(),
                )
                .is_some();
                gates.push(model::GateSnapshot {
                    state,
                    committed,
                    available: true,
                });
            }
        } else {
            for link in &response.links {
                let available = link.resolved_milestone_id.is_some()
                    && !matches!(
                        link.review_state.as_deref(),
                        Some("project_inaccessible") | Some("milestone_deleted")
                    );
                gates.push(model::GateSnapshot {
                    state: link.state,
                    committed: link.committed,
                    available,
                });
            }
        }
        let measurement = model::compute_measurement(mode, &gates);
        let criteria = service::normalize_optional_text(
            body.acceptance_criteria.as_deref(),
            2_000,
        )
        .or_else(|| response.preview.acceptance_criteria.clone());
        let approver_id = body.approver_id.or(response.preview.approver_id);
        let approver_name = if approver_id == response.preview.approver_id {
            response.preview.approver_name.clone()
        } else if let Some(id) = approver_id {
            let names = store::load_user_names(&mut conn, &[id])?;
            names.get(&id).cloned()
        } else {
            None
        };
        let effect = model::tracking_effect(
            scope.start_value,
            response.preview.current_value,
            scope.target_value,
            mode,
            measurement,
            criteria,
            approver_id,
            approver_name,
            response.preview.existing_source_kind.clone(),
            response.preview.active_autotask_run,
        );
        response.preview = effect;
        response.measurement_mode = mode;
        response.numerator = measurement.numerator;
        response.denominator = measurement.denominator;
        response.ratio = measurement.ratio;
        response.project_revision = preview_revision;
        if let Some(project_id) = project_filter {
            response.project_id = Some(project_id);
        }
        Ok::<_, MilestoneError>(response)
    })
    .await
    .map_err(|error| MilestoneError::Goals(GoalsError::Database(error.to_string())))??;
    Ok(Json(response))
}
