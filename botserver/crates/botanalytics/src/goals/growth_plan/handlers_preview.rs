//! Preview, initiative, assignment, reconciliation and read-only revenue routes.

use super::assign::{apply_assignment_preview, assign_work};
use super::initiatives::{decompose_work_items, propose_initiatives, InitiativeContext};
use super::reconcile::build_reconcile_report;
use super::reconcile_draft::{apply_report_to_draft, enrich_request_from_draft};
use super::reconcile_read::read_only_revenue_answer;
use super::review::build_review;
use super::store;
use super::types::*;
use super::*;
use axum::Json;

fn invalidate_approval(draft: &mut GrowthPlanDraft, reason: &str) {
    if let Some(approval) = draft.approval.as_mut() {
        approval.valid = false;
        approval.invalidated_reason = Some(reason.to_string());
    }
}

pub async fn preview_growth_plan_assignment(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(mut request): Json<AssignmentRequest>,
) -> Result<Json<AssignmentPreview>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let user_id = user.user_id;
    let role = super::handlers::server_actor_role(&user);
    let preview = tokio::task::spawn_blocking(move || -> Result<AssignmentPreview, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if !super::handlers::may_edit_draft(&draft, user_id, &role) {
            return Err(GrowthPlanError::forbidden("read_only_observer"));
        }
        if request.work_items.is_empty() {
            request.work_items = draft.work_items.clone();
        }
        if request.people.is_empty() {
            request.people = draft
                .assignment_preview
                .people
                .iter()
                .map(|person| PersonInput {
                    user_id: person.user_id,
                    name: person.name.clone(),
                    active: Some(person.active),
                    in_scope: Some(person.in_scope),
                    role_eligible: Some(person.role_eligible),
                    working_hours: person.weekly_hours,
                    leave_hours: Some(person.leave_hours),
                    timezone: person.timezone.clone(),
                    ..PersonInput::default()
                })
                .collect();
        }
        if request.pinned.is_empty() {
            request.pinned = draft
                .assignment_preview
                .assignments
                .iter()
                .filter(|assignment| assignment.pinned)
                .cloned()
                .collect();
        }
        let preview = assign_work(&request);
        if request.rerun_department_id.is_none() {
            let mut work_items = request.work_items.clone();
            apply_assignment_preview(&mut work_items, &preview);
            draft.work_items = work_items;
        } else {
            let mut merged_items = draft.work_items.clone();
            apply_assignment_preview(&mut merged_items, &preview);
            for item in merged_items.iter_mut() {
                if preview
                    .preserved_department_ids
                    .contains(&item.unit_id.unwrap_or(Uuid::nil()))
                {
                    if let Some(existing) = draft
                        .work_items
                        .iter()
                        .find(|old| old.item_key == item.item_key)
                        .and_then(|old| old.assignment.clone())
                    {
                        item.assignment = Some(existing);
                    }
                }
            }
            draft.work_items = merged_items;
        }
        draft.assignment_preview = preview.clone();
        draft.revision = draft.revision.saturating_add(1);
        draft.updated_at = Utc::now();
        draft.edits_preserved = true;
        invalidate_approval(&mut draft, "assignment_changed");
        let notifications = draft.notifications.clone();
        draft.review = build_review(super::review::ReviewSources {
            draft_id,
            revision: draft.revision,
            revenue: &draft.revenue,
            org_units: &draft.org_units,
            objectives: &draft.objectives,
            contributions: &draft.contributions,
            reconciliation: &draft.contribution_reconciliation,
            initiatives: &draft.initiatives,
            work_items: &draft.work_items,
            assignment: &draft.assignment_preview,
            notifications: &notifications,
            approval: draft.approval.as_ref(),
            consent_history: &draft.consent_history,
            actor_role: &role,
            revenue_changed: false,
            restricted_finance: draft.revenue.finance_detail_restricted,
        });
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        Ok(preview)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    let _ = preview.rerun_department_id;
    Ok(Json(preview))
}

pub async fn preview_growth_plan_initiatives(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<InitiativePreviewRequest>,
) -> Result<Json<InitiativePreviewResponse>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let user_id = user.user_id;
    let role = super::handlers::server_actor_role(&user);
    let response = tokio::task::spawn_blocking(move || -> Result<InitiativePreviewResponse, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if !super::handlers::may_edit_draft(&draft, user_id, &role) {
            return Err(GrowthPlanError::forbidden("read_only_observer"));
        }
        let existing_projects = if request.existing_projects.is_empty() {
            draft
                .initiatives
                .iter()
                .filter_map(|initiative| {
                    initiative.existing_project_id.map(|id| ExistingProjectRef {
                        id,
                        name: initiative.title.clone(),
                        description: Some(initiative.scope.clone()),
                        unit_ids: initiative.team_ids.clone(),
                        start_date: initiative.start_date,
                        end_date: initiative.finish_date,
                        status: "active".to_string(),
                        supported_key_result_keys: initiative.key_result_keys.clone(),
                        tags: Vec::new(),
                    })
                })
                .collect()
        } else {
            request.existing_projects.clone()
        };
        let context = InitiativeContext {
            draft_id,
            revision: draft.revision.saturating_add(1),
            units: draft.org_units.clone(),
            objectives: draft.objectives.clone(),
            contributions: draft.contributions.clone(),
            existing_projects,
            period_start: draft.revenue.target_window_start,
            period_end: draft.revenue.target_window_end,
            currency: draft.currency.clone(),
            rerun_unit_id: request.rerun_unit_id,
            pinned_item_keys: request.pinned_item_keys.clone(),
            excluded_item_keys: request.excluded_item_keys.clone(),
            previous: draft.initiatives.clone(),
            available_hours_by_unit: draft
                .assignment_preview
                .people
                .iter()
                .filter_map(|person| {
                    person
                        .available_hours
                        .map(|hours| (person.user_id, hours))
                })
                .fold(std::collections::BTreeMap::new(), |mut map, (user_id, hours)| {
                    let unit_ids: Vec<Uuid> = draft
                        .work_items
                        .iter()
                        .filter_map(|item| {
                            item.assignment
                                .as_ref()
                                .filter(|assignment| assignment.user_id == user_id)
                                .and_then(|_| item.unit_id)
                        })
                        .collect();
                    for unit_id in unit_ids {
                        *map.entry(unit_id).or_insert(0.0) += hours;
                    }
                    map
                }),
        };
        let initiatives = propose_initiatives(&context)?;
        draft.revision = draft.revision.saturating_add(1);
        let mut work_items = decompose_work_items(&context, &initiatives);
        let assignment = assign_work(&AssignmentRequest {
            department_id: None,
            rerun_department_id: None,
            preserve_department_ids: Vec::new(),
            work_items: work_items.clone(),
            people: draft
                .assignment_preview
                .people
                .iter()
                .map(|person| PersonInput {
                    user_id: person.user_id,
                    name: person.name.clone(),
                    active: Some(person.active),
                    in_scope: Some(person.in_scope),
                    role_eligible: Some(person.role_eligible),
                    working_hours: person.weekly_hours,
                    leave_hours: Some(person.leave_hours),
                    timezone: person.timezone.clone(),
                    ..PersonInput::default()
                })
                .collect(),
            bookings: Vec::new(),
            pinned: Vec::new(),
            locked_task_ids: Vec::new(),
            week_key: None,
            due_date: None,
        });
        apply_assignment_preview(&mut work_items, &assignment);
        draft.initiatives = initiatives.clone();
        draft.work_items = work_items.clone();
        draft.assignment_preview = assignment;
        draft.updated_at = Utc::now();
        draft.edits_preserved = true;
        invalidate_approval(&mut draft, "initiatives_regenerated");
        let notifications = draft.notifications.clone();
        draft.review = build_review(super::review::ReviewSources {
            draft_id,
            revision: draft.revision,
            revenue: &draft.revenue,
            org_units: &draft.org_units,
            objectives: &draft.objectives,
            contributions: &draft.contributions,
            reconciliation: &draft.contribution_reconciliation,
            initiatives: &draft.initiatives,
            work_items: &draft.work_items,
            assignment: &draft.assignment_preview,
            notifications: &notifications,
            approval: draft.approval.as_ref(),
            consent_history: &draft.consent_history,
            actor_role: &role,
            revenue_changed: false,
            restricted_finance: draft.revenue.finance_detail_restricted,
        });
        let goals_return_link = super::compose::deep_link_for(
            draft_id,
            draft.revision,
            &draft.period,
            draft.branch_id,
            draft.intent.detail_unit.as_deref(),
        );
        draft.deep_link = goals_return_link.clone();
        draft.updated_at = Utc::now();
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        let project_preview_link = format!(
            "app://project?growth_plan_id={draft_id}&revision={}&preview=wbs",
            draft.revision
        );
        Ok(InitiativePreviewResponse {
            draft_id,
            revision: draft.revision,
            initiatives,
            work_items,
            project_preview_link,
            goals_return_link,
            zero_live_records: true,
        })
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(response))
}

pub async fn reconcile_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(mut request): Json<ReconcileRequest>,
) -> Result<Json<ReconcileReport>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let role = super::handlers::server_actor_role(&user);
    let user_id = user.user_id;
    let report = tokio::task::spawn_blocking(move || -> Result<ReconcileReport, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if !super::handlers::may_edit_draft(&draft, user_id, &role) {
            return Err(GrowthPlanError::forbidden("read_only_observer"));
        }
        let now = Utc::now();
        let report = if let Some(decision) = &request.proposal_decision {
            if draft.revenue.finance_detail_restricted {
                return Err(GrowthPlanError::forbidden("financial_detail_restricted"));
            }
            super::reconcile::decide_proposal(draft.reconcile.as_ref(), decision)?
        } else {
            enrich_request_from_draft(&mut request, &draft, Some(&role), now);
            build_reconcile_report(&request, Some(draft_id), now)?
        };
        apply_report_to_draft(&mut draft, &report);
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        Ok(report)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(report))
}

pub async fn reconcile_growth_plan(
    user: AuthenticatedUser,
    Json(request): Json<ReconcileRequest>,
) -> Result<Json<ReconcileReport>, GrowthPlanError> {
    let role = super::handlers::server_actor_role(&user);
    if super::handlers::finance_restricted_for_role(&role) {
        return Err(GrowthPlanError::forbidden("financial_detail_restricted"));
    }
    let report = build_reconcile_report(&request, None, Utc::now())?;
    Ok(Json(report))
}

pub async fn read_growth_plan_revenue(
    user: AuthenticatedUser,
    Query(query): Query<RevenueQuery>,
) -> Result<Json<RevenueReadResponse>, GrowthPlanError> {
    query_growth_plan_revenue(user, Json(query)).await
}

pub async fn query_growth_plan_revenue(
    user: AuthenticatedUser,
    Json(query): Json<RevenueQuery>,
) -> Result<Json<RevenueReadResponse>, GrowthPlanError> {
    let role = super::handlers::server_actor_role(&user);
    if super::handlers::finance_restricted_for_role(&role) {
        return Err(GrowthPlanError::forbidden("financial_detail_restricted"));
    }
    Ok(Json(read_only_revenue_answer(&query, Utc::now())))
}
