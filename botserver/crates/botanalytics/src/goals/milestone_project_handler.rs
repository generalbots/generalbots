//! #4270 — project-side milestone candidate and linked-gate view.

use super::milestone_api_types::{MilestoneError, MilestoneQuery};
use super::milestone_model::{self as model, LoadedProject};
use super::milestone_service as service;
use super::milestone_snapshot::{self as snapshot};
use super::milestone_store::{self as store, LinkContextRow, MilestoneEventRecord};
use super::*;
use std::collections::{HashMap, HashSet};

fn context_visible(
    scope: &super::ActorScope,
    row: &LinkContextRow,
    viewer_ids: &[Uuid],
) -> bool {
    super::objective_visible_in_scope(
        scope,
        &row.visibility,
        row.objective_owner,
        row.department_id,
        row.team_id,
        viewer_ids,
    )
}

fn latest_for<'a>(
    link_id: Uuid,
    events: &'a [MilestoneEventRecord],
) -> Option<&'a MilestoneEventRecord> {
    snapshot::latest_event(link_id, events)
}

fn task_for_row<'a>(
    project: &'a LoadedProject,
    row: &LinkContextRow,
) -> Option<&'a model::SnapshotTask> {
    model::resolve_milestone_task(project, row.milestone_id, row.milestone_source_uid)
}

fn meta_for_row(
    row: &LinkContextRow,
    events: &[MilestoneEventRecord],
    names: &HashMap<Uuid, String>,
) -> model::MilestoneMeta {
    let mode =
        MeasurementMode::parse(&row.measurement_mode).unwrap_or_default();
    let latest = latest_for(row.link_id, events);
    let latest_type = latest.and_then(|event| snapshot::event_type(&event.event_type));
    let accepted = events
        .iter()
        .filter(|event| event.link_id == row.link_id && event.event_type == "accepted")
        .max_by(|left, right| left.created_at.cmp(&right.created_at));
    model::MilestoneMeta {
        measurement_mode: mode,
        acceptance_criteria: row.acceptance_criteria.clone(),
        approver_id: row.approver_id,
        approver_name: row.approver_id.and_then(|id| names.get(&id).cloned()),
        latest_event_type: latest_type,
        evidence_ref: latest
            .and_then(|event| event.evidence_ref.clone())
            .or_else(|| accepted.and_then(|event| event.evidence_ref.clone())),
        evidence_at: accepted
            .map(|event| event.created_at)
            .or_else(|| latest.map(|event| event.created_at)),
        accepted_at: accepted.map(|event| event.created_at),
        accepted_revision: accepted
            .map(|event| u64::try_from(event.project_revision).unwrap_or(0)),
    }
}

/// `GET /api/goals/milestones?project_id=...` — committed revision, candidate
/// milestones and linked key result gates for the shared picker.
pub async fn list_project_milestones(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<MilestoneQuery>,
) -> Result<Json<ProjectMilestonesResponse>, MilestoneError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let project_id = query
        .project_id
        .ok_or_else(|| MilestoneError::validation("project_required"))?;
    let actor_org = service::actor_org(&user);
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let viewer_ids = viewer_ids(&pool, &user);
    let response = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let project = service::require_project(
            &mut conn,
            org_id,
            actor_org,
            is_admin,
            project_id,
        )?;
        let actor = super::org_unit_store::load_scope(
            &mut conn,
            org_id,
            branch_id,
            user_id,
            &viewer_ids,
            is_admin,
        )?;
        let rows = store::load_links_with_context(
            &mut conn,
            org_id,
            branch_id,
            Some(project_id),
        )?;
        let visible_rows: Vec<LinkContextRow> = rows
            .into_iter()
            .filter(|row| context_visible(&actor, row, &viewer_ids))
            .collect();
        let visible_ids: Vec<Uuid> = visible_rows.iter().map(|row| row.link_id).collect();
        let events = store::load_events_for_links(
            &mut conn,
            org_id,
            branch_id,
            &visible_ids,
        )?;
        let mut user_ids: HashSet<Uuid> = events.iter().map(|event| event.actor_id).collect();
        for row in &visible_rows {
            if let Some(id) = row.approver_id {
                user_ids.insert(id);
            }
        }
        let user_ids: Vec<Uuid> = user_ids.into_iter().collect();
        let names = store::load_user_names(&mut conn, &user_ids)?;
        let now = Utc::now();
        let mut link_views = Vec::with_capacity(visible_rows.len());
        for row in &visible_rows {
            let task = task_for_row(&project, row);
            let meta = meta_for_row(row, &events, &names);
            let latest_type = meta.latest_event_type;
            let (state, review_state, review_reasons, evidence_ref, accepted_at, accepted_revision) =
                match task {
                    Some(task) => {
                        let info = model::milestone_info(&project, task, &meta, now);
                        (
                            info.state,
                            info.review_state,
                            info.review_reasons,
                            info.evidence_ref,
                            info.accepted_at,
                            info.accepted_revision,
                        )
                    }
                    None => {
                        let state = model::gate_state(None, latest_type);
                        let (review_state, review_reasons) = model::evidence_review_state(
                            true,
                            false,
                            latest_type,
                            meta.evidence_ref.as_deref(),
                            meta.evidence_at,
                            false,
                            now,
                        );
                        let accepted = events
                            .iter()
                            .filter(|event| {
                                event.link_id == row.link_id
                                    && event.event_type == "accepted"
                            })
                            .max_by(|left, right| left.created_at.cmp(&right.created_at));
                        (
                            state,
                            review_state,
                            review_reasons,
                            meta.evidence_ref.clone(),
                            accepted.map(|event| event.created_at),
                            accepted.map(|event| {
                                u64::try_from(event.project_revision).unwrap_or(0)
                            }),
                        )
                    }
                };
            link_views.push(ProjectMilestoneLinkView {
                link_id: row.link_id,
                key_result_id: row.key_result_id,
                key_result_title: row.key_result_title.clone(),
                objective_id: row.objective_id,
                objective_title: row.objective_title.clone(),
                state,
                measurement_mode: meta.measurement_mode,
                evidence_ref,
                accepted_at,
                accepted_revision,
                review_state,
                review_reasons,
            });
        }
        let mut milestones = Vec::new();
        for task in project
            .tasks
            .iter()
            .filter(|task| model::is_milestone_task(task))
        {
            let Some(id) = model::task_id(task) else {
                continue;
            };
            let uid = model::task_source_uid(task);
            let matching = visible_rows.iter().find(|row| {
                row.milestone_id == id
                    || row
                        .milestone_source_uid
                        .zip(uid)
                        .map(|(left, right)| left == right)
                        .unwrap_or(false)
            });
            if let Some(row) = matching {
                let meta = meta_for_row(row, &events, &names);
                milestones.push(model::milestone_info(&project, task, &meta, now));
            } else {
                let meta = model::MilestoneMeta {
                    measurement_mode: MeasurementMode::EvidenceOnly,
                    acceptance_criteria: None,
                    approver_id: None,
                    approver_name: None,
                    latest_event_type: None,
                    evidence_ref: None,
                    evidence_at: None,
                    accepted_at: None,
                    accepted_revision: None,
                };
                milestones.push(model::milestone_info(&project, task, &meta, now));
            }
        }
        milestones.sort_by(|left, right| {
            left.wbs
                .cmp(&right.wbs)
                .then_with(|| left.name.cmp(&right.name))
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok::<_, MilestoneError>(ProjectMilestonesResponse {
            project_id: project.id,
            project_name: project.name.clone(),
            project_revision: project.revision,
            milestones,
            links: link_views,
        })
    })
    .await
    .map_err(|error| MilestoneError::Goals(GoalsError::Database(error.to_string())))??;
    Ok(Json(response))
}
