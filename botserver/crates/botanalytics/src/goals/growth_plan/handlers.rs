//! HTTP handlers for the growth-plan flow (#4294, #4297).

use super::assign::{apply_assignment_preview, assign_work};
use super::cascade::{build_org_units, reconcile_contributions, UnitBuildInput};
use super::compose::{compose_draft, deep_link_for, intent_key, ComposeInput};
use super::initiatives::{decompose_work_items, propose_initiatives, InitiativeContext};
use super::intent::classify_prompt;
use super::money::resolve_revenue;
use super::publish::publish_plan;
use super::review::{bind_approval, build_notifications, build_review, consent_record, ReviewSources};
use super::store;
use super::types::*;
use super::*;
use axum::Json;
use std::collections::HashMap;

pub fn server_actor_role(user: &AuthenticatedUser) -> String {
    if user.is_admin() {
        return "admin".to_string();
    }
    for key in ["growth_role", "role"] {
        if let Some(value) = user.metadata.get(key) {
            let lowered = value.trim().to_ascii_lowercase();
            if matches!(
                lowered.as_str(),
                "vp" | "department_head" | "manager" | "lead" | "read_only_observer" | "observer" | "viewer" | "restricted_viewer"
            ) {
                return lowered;
            }
        }
    }
    "manager".to_string()
}

fn load_org_context(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    user: &AuthenticatedUser,
    is_admin: bool,
) -> Result<(Vec<OrgUnitRecord>, Vec<OrgUnitMemberRecord>, HashMap<Uuid, String>, Vec<Uuid>), GoalsError> {
    let units = org_unit_store::load_units(conn, org_id, branch_id)?;
    let mut members = Vec::new();
    for unit in &units {
        members.extend(org_unit_store::list_members(conn, org_id, branch_id, unit.id)?);
    }
    let mut names: HashMap<Uuid, String> = HashMap::new();
    let mut ids: Vec<Uuid> = members.iter().map(|member| member.user_id).collect();
    ids.sort_unstable();
    ids.dedup();
    if !ids.is_empty() {
        let rows: Vec<(Uuid, String)> = crate::schema::users::table
            .filter(crate::schema::users::id.eq_any(&ids))
            .select((crate::schema::users::id, crate::schema::users::username))
            .load(conn)?;
        names.extend(rows);
    }
    let scope = org_unit_store::load_scope(
        conn,
        org_id,
        branch_id,
        user.user_id,
        &viewer_ids(conn, user),
        is_admin,
    )?;
    let restricted = if is_admin {
        Vec::new()
    } else {
        let readable = scope.readable_units();
        units
            .iter()
            .filter(|unit| !readable.contains(&unit.id) && !scope.leads_subtree_of(unit.id))
            .map(|unit| unit.id)
            .collect()
    };
    Ok((units, members, names, restricted))
}

fn viewer_ids(conn: &mut PgConnection, user: &AuthenticatedUser) -> Vec<Uuid> {
    let mut ids = vec![user.user_id];
    if let Some(email) = user.email.as_deref() {
        #[derive(diesel::QueryableByName)]
        struct ViewerRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        if let Ok(rows) = diesel::sql_query("SELECT id FROM users WHERE lower(email) = lower($1)")
            .bind::<diesel::sql_types::Text, _>(email)
            .load::<ViewerRow>(conn)
        {
            ids.extend(rows.into_iter().map(|row| row.id));
        }
    }
    ids
}

#[derive(Debug, Default, Deserialize)]
pub struct DraftQuery {
    pub detail_unit: Option<String>,
    pub revision: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct ApproveDraftRequest {
    #[serde(default)]
    pub approver_id: Option<Uuid>,
    #[serde(default)]
    pub role: Option<String>,
    pub expected_revision: u32,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct RejectDraftRequest {
    pub expected_revision: u32,
    pub branch_key: String,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CancelDraftRequest {
    #[serde(default)]
    pub expected_revision: Option<u32>,
    #[serde(default)]
    pub reason: Option<String>,
}

fn apply_detail_filter(draft: &mut GrowthPlanDraft, detail: &str) {
    let lowered = detail.trim().to_ascii_lowercase();
    if lowered.is_empty() {
        return;
    }
    let matched: Vec<Uuid> = draft
        .org_units
        .iter()
        .filter(|unit| {
            unit.name.to_ascii_lowercase().contains(&lowered)
                || unit.slug.eq_ignore_ascii_case(&lowered)
                || unit.id.to_string() == lowered
        })
        .map(|unit| unit.id)
        .collect();
    if matched.is_empty() {
        return;
    }
    for unit in draft.org_units.iter_mut() {
        let self_match = matched.contains(&unit.id);
        let child = unit
            .parent_id
            .map(|parent| matched.contains(&parent))
            .unwrap_or(false);
        let ancestor = draft.org_units.iter().any(|candidate| {
            matched.contains(&candidate.id)
                && draft
                    .org_units
                    .iter()
                    .find(|parent| parent.id == unit.parent_id)
                    .map(|parent| parent.parent_id == Some(candidate.id))
                    .unwrap_or(false)
        });
        unit.included = unit.included && (self_match || child || ancestor);
    }
    draft.intent.detail_unit = Some(detail.trim().to_string());
    draft.intent.organizational_scope = format!("unit:{}", detail.trim());
    draft.deep_link = deep_link_for(
        draft.draft_id,
        draft.revision,
        &draft.period,
        draft.branch_id,
        Some(detail.trim()),
    );
}

pub async fn create_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(request): Json<GrowthPlanDraftRequest>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let actor_role = server_actor_role(&user);
    let user_id = user.user_id;
    let parsed = classify_prompt(&request.intent);
    let existing_plan_id = request.plan_id;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let now = Utc::now();
        if let Some(plan_id) = existing_plan_id {
            let existing = store::load_draft(&mut conn, org_id, branch_id, plan_id)?
                .ok_or_else(|| GrowthPlanError::not_found(plan_id))?;
            if matches!(parsed.kind, RequestKind::DetailOnly) {
                if let Some(detail) = parsed.detail_unit.clone().or(request.detail_unit.clone()) {
                    let mut updated = existing;
                    apply_detail_filter(&mut updated, &detail);
                    updated.updated_at = now;
                    return Ok(updated);
                }
            }
            if matches!(parsed.kind, RequestKind::Cancel) {
                let mut cancelled = existing;
                cancelled.status = "cancelled".to_string();
                cancelled.updated_at = now;
                cancelled.consent_history.push(consent_record(
                    cancelled.draft_id,
                    cancelled.revision,
                    user_id,
                    &actor_role,
                    "cancel",
                    Some("cancel requested"),
                    false,
                    None,
                ));
                store::save_draft(
                    &mut conn,
                    super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
                    &cancelled,
                )?;
                return Ok(cancelled);
            }
            let (units, members, names, restricted) =
                load_org_context(&mut conn, org_id, branch_id, &user, user.is_admin())?;
            let existing_objectives =
                store::load_existing_objectives(&mut conn, org_id, branch_id)?;
            let revision = existing.revision;
            let mut updated = compose_draft(ComposeInput {
                draft_id: existing.draft_id,
                revision,
                org_id,
                branch_id,
                created_by: existing.created_by,
                request: &request,
                units,
                members,
                member_names: names,
                existing_objectives,
                restricted_unit_ids: restricted,
                actor_role: &actor_role,
                restricted_finance: existing.revenue.finance_detail_restricted,
                now,
            });
            updated.edits_preserved = existing.edits_preserved;
            updated.consent_history = existing.consent_history;
            updated.approval = existing.approval;
            updated.publication = existing.publication;
            updated.status = existing.status;
            return Ok(updated);
        }
        let intended_period = request
            .period
            .clone()
            .or_else(|| parsed.target_period.clone())
            .unwrap_or_else(|| "current".to_string());
        let currency = request
            .currency
            .clone()
            .or_else(|| request.revenue.as_ref().and_then(|r| r.currency.clone()))
            .unwrap_or_else(|| "BRL".to_string());
        let key = format!(
            "growth-plan:{}:{}:{}:{}:{}",
            branch_id,
            parsed.kind_label(),
            request.intent.trim().to_ascii_lowercase(),
            intended_period,
            currency
        );
        let draft_id = stable_item_id(Uuid::nil(), &key);
        if let Some(existing) = store::load_draft(&mut conn, org_id, branch_id, draft_id)? {
            if matches!(parsed.kind, RequestKind::DetailOnly) {
                if let Some(detail) = parsed.detail_unit.clone().or(request.detail_unit.clone()) {
                    let mut updated = existing;
                    apply_detail_filter(&mut updated, &detail);
                    return Ok(updated);
                }
            }
            return Ok(existing);
        }
        let (units, members, names, restricted) =
            load_org_context(&mut conn, org_id, branch_id, &user, user.is_admin())?;
        let existing_objectives = store::load_existing_objectives(&mut conn, org_id, branch_id)?;
        let draft = compose_draft(ComposeInput {
            draft_id,
            revision: 1,
            org_id,
            branch_id,
            created_by: user_id,
            request: &request,
            units,
            members,
            member_names: names,
            existing_objectives,
            restricted_unit_ids: restricted,
            actor_role: &actor_role,
            restricted_finance: false,
            now,
        });
        if matches!(parsed.kind, RequestKind::ReadOnlyRevenueQuery | RequestKind::Cancel)
            || draft.status == "read_only"
            || draft.status == "cancelled"
        {
            return Ok(draft);
        }
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        Ok(draft)
    })
    .await
    .map_err(|error| GrowthPlanError::database(error))??;
    Ok(Json(draft))
}

pub async fn get_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    Path(draft_id): Path<Uuid>,
    Query(query): Query<DraftQuery>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let mut draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))
    })
    .await
    .map_err(GrowthPlanError::database)??;
    if let Some(detail) = query.detail_unit.as_deref() {
        apply_detail_filter(&mut draft, detail);
    }
    Ok(Json(draft))
}

pub async fn update_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(edit): Json<PlanEditRequest>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let role = server_actor_role(&user);
    let user_id = user.user_id;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if !review::can_edit_plan(&role) {
            return Err(GrowthPlanError::forbidden("read_only_observer"));
        }
        if let Some(expected) = edit.expected_revision {
            if expected != draft.revision {
                return Err(GrowthPlanError::conflict("stale_revision", draft_id));
            }
        }
        let previous_revision = draft.revision;
        let old_revenue = draft.revenue.clone();
        if let Some(revenue_input) = edit.revenue.as_ref() {
            let revenue = resolve_revenue(
                revenue_input,
                None,
                Some(&draft.revenue.metric),
                draft.revenue.comparison_period.as_deref(),
                Some(&draft.currency),
                draft.revenue.requested_relative_change.as_deref(),
                Some(&draft.period),
                draft.revenue.finance_detail_restricted,
                Utc::now(),
            );
            draft.revenue = revenue;
            draft.revenue.baseline_changed_from_approved =
                old_revenue.baseline.as_ref().map(|value| value.amount.clone())
                    != draft.revenue.baseline.as_ref().map(|value| value.amount.clone());
            if draft.revenue.baseline_changed_from_approved {
                draft.revenue.historical_change_note = Some(
                    "baseline changed since the approved commitment; explicit review required before replacing it"
                        .to_string(),
                );
            }
            if let Some(delta) = draft.revenue.incremental_delta.as_ref() {
                draft.contribution_reconciliation = reconcile_contributions(
                    Some(delta.amount.as_str()),
                    &draft.contributions,
                    &draft.currency,
                );
            }
        }
        if let Some(contributions) = edit.contributions.as_ref() {
            draft.contributions = contributions.clone();
            draft.contribution_reconciliation = reconcile_contributions(
                draft
                    .revenue
                    .incremental_delta
                    .as_ref()
                    .map(|delta| delta.amount.as_str()),
                &draft.contributions,
                &draft.currency,
            );
            draft.edits_preserved = true;
        }
        if let Some(keys) = edit.included_initiative_keys.as_ref() {
            publish::apply_subset_selection(&mut draft, keys);
            draft.edits_preserved = true;
        }
        if let Some(work_items) = edit.work_items.as_ref() {
            draft.work_items = work_items.clone();
            draft.edits_preserved = true;
        }
        if let Some(detail) = edit.detail_unit.as_deref() {
            apply_detail_filter(&mut draft, detail);
        }
        if draft.revision == previous_revision {
            draft.revision = draft.revision.saturating_add(1);
        }
        draft.updated_at = Utc::now();
        // Edits never imply publish consent; they invalidate any prior approval.
        let mut approval = draft.approval.clone();
        if let Some(existing) = approval.as_mut() {
            existing.valid = false;
            existing.invalidated_reason = Some("plan_edited_after_approval".to_string());
        }
        let consent = consent_record(
            draft_id,
            draft.revision,
            user_id,
            &role,
            "edit",
            edit.note.as_deref(),
            false,
            None,
        );
        draft.consent_history.push(consent.clone());
        draft.approval = approval;
        let notifications = draft.notifications.clone();
        let review = build_review(ReviewSources {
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
            revenue_changed: draft.revenue.baseline_changed_from_approved,
            restricted_finance: draft.revenue.finance_detail_restricted,
        });
        draft.review = review;
        store::save_consent(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            draft_id,
            &consent,
        )?;
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        Ok(draft)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(draft))
}

pub async fn review_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
) -> Result<Json<ReviewResponse>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let role = server_actor_role(&user);
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))
    })
    .await
    .map_err(GrowthPlanError::database)??;
    let review = build_review(ReviewSources {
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
        notifications: &draft.notifications,
        approval: draft.approval.as_ref(),
        consent_history: &draft.consent_history,
        actor_role: &role,
        revenue_changed: draft.revenue.baseline_changed_from_approved,
        restricted_finance: draft.revenue.finance_detail_restricted,
    });
    Ok(Json(ReviewResponse {
        draft_id,
        revision: draft.revision,
        review,
        zero_live_records: true,
    }))
}

pub async fn approve_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<ApproveDraftRequest>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let role = server_actor_role(&user);
    let user_id = user.user_id;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if request.expected_revision != draft.revision {
            return Err(GrowthPlanError::conflict("stale_revision", draft_id));
        }
        let approver_id = request.approver_id.unwrap_or(user_id);
        let approval = bind_approval(
            draft_id,
            draft.revision,
            approver_id,
            &role,
            request.note.as_deref(),
            request.expected_revision,
            &draft.review.plan_hash,
            &draft.review.diff,
        )?;
        draft.approval = Some(approval.clone());
        let consent = consent_record(
            draft_id,
            draft.revision,
            user_id,
            &role,
            "approve",
            request.note.as_deref(),
            true,
            Some(&approval.plan_hash),
        );
        draft.consent_history.push(consent.clone());
        draft.updated_at = Utc::now();
        let notifications = draft.notifications.clone();
        let updated_review = build_review(ReviewSources {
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
            revenue_changed: draft.revenue.baseline_changed_from_approved,
            restricted_finance: draft.revenue.finance_detail_restricted,
        });
        draft.review = updated_review;
        store::save_consent(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            draft_id,
            &consent,
        )?;
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        Ok(draft)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(draft))
}

pub async fn publish_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<PublishRequest>,
) -> Result<Json<PublishResponse>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let role = server_actor_role(&user);
    let user_id = user.user_id;
    let response = tokio::task::spawn_blocking(move || -> Result<PublishResponse, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if request.consent == Some(true) && !request.resume.unwrap_or(false) {
            let consent = consent_record(
                draft_id,
                draft.revision,
                user_id,
                &role,
                "publish",
                request.notification_preview.as_deref(),
                true,
                Some(&draft.review.plan_hash),
            );
            draft.consent_history.push(consent.clone());
            store::save_consent(
                &mut conn,
                super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
                draft_id,
                &consent,
            )?;
            store::save_draft(
                &mut conn,
                super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
                &draft,
            )?;
        }
        let response = publish_plan(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &mut draft,
            &request,
            &role,
        )?;
        Ok(response)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(response))
}

pub async fn reject_growth_plan_branch(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<RejectDraftRequest>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let role = server_actor_role(&user);
    let user_id = user.user_id;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if request.expected_revision != draft.revision {
            return Err(GrowthPlanError::conflict("stale_revision", draft_id));
        }
        for initiative in draft.initiatives.iter_mut() {
            if initiative.item_key == request.branch_key
                || initiative.title.eq_ignore_ascii_case(&request.branch_key)
            {
                initiative.included = false;
                initiative.excluded_reason = Some(
                    request
                        .reason
                        .clone()
                        .unwrap_or_else(|| "rejected_branch".to_string()),
                );
            }
        }
        draft.contribution_reconciliation = reconcile_contributions(
            draft
                .revenue
                .incremental_delta
                .as_ref()
                .map(|delta| delta.amount.as_str()),
            &draft.contributions,
            &draft.currency,
        );
        if let Some(existing) = draft.approval.as_mut() {
            existing.valid = false;
            existing.invalidated_reason = Some("branch_rejected".to_string());
        }
        let consent = consent_record(
            draft_id,
            draft.revision,
            user_id,
            &role,
            "reject",
            request.reason.as_deref(),
            false,
            Some(&request.branch_key),
        );
        draft.consent_history.push(consent.clone());
        draft.updated_at = Utc::now();
        let updated_review = build_review(ReviewSources {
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
            notifications: &draft.notifications,
            approval: draft.approval.as_ref(),
            consent_history: &draft.consent_history,
            actor_role: &role,
            revenue_changed: false,
            restricted_finance: draft.revenue.finance_detail_restricted,
        });
        draft.review = updated_review;
        store::save_consent(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            draft_id,
            &consent,
        )?;
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        Ok(draft)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(draft))
}

pub async fn cancel_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(request): Json<CancelDraftRequest>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let role = server_actor_role(&user);
    let user_id = user.user_id;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if let Some(expected) = request.expected_revision {
            if expected != draft.revision {
                return Err(GrowthPlanError::conflict("stale_revision", draft_id));
            }
        }
        draft.status = "cancelled".to_string();
        draft.publication.cancelled = true;
        if let Some(existing) = draft.approval.as_mut() {
            existing.valid = false;
            existing.invalidated_reason = Some("plan_cancelled".to_string());
        }
        let consent = consent_record(
            draft_id,
            draft.revision,
            user_id,
            &role,
            "cancel",
            request.reason.as_deref(),
            false,
            None,
        );
        draft.consent_history.push(consent.clone());
        draft.updated_at = Utc::now();
        store::save_consent(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            draft_id,
            &consent,
        )?;
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        Ok(draft)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(draft))
}

// Keep helper imports referenced by the module when preview endpoints are built.
#[allow(dead_code)]
fn _preview_helpers(
    _: &AssignmentRequest,
    _: &InitiativeContext,
    _: &InitiativePreviewRequest,
) -> (AssignmentPreview, Vec<InitiativeProposal>, Vec<WorkItemProposal>, Vec<NotificationPreview>) {
    (
        assign_work(&AssignmentRequest {
            department_id: None,
            rerun_department_id: None,
            preserve_department_ids: Vec::new(),
            work_items: Vec::new(),
            people: Vec::new(),
            bookings: Vec::new(),
            pinned: Vec::new(),
            locked_task_ids: Vec::new(),
            week_key: None,
            due_date: None,
        }),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    )
}
