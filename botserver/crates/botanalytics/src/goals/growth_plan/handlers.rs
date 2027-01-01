//! HTTP handlers for the growth-plan flow (#4294, #4297).

use super::cascade::{reconcile_contributions, stable_item_id};
use super::compose::{compose_draft, deep_link_for, ComposeInput};
use super::intent::classify_prompt;
use super::money::resolve_revenue;
use super::publish::{publish_plan, reject_branch};
use super::review::{
    bind_approval_scoped, build_review, consent_record, is_observer_role, ReviewSources,
};
use super::store;
use super::types::*;
use super::*;
use axum::Json;
use std::collections::HashMap;

pub fn server_actor_role(user: &AuthenticatedUser, membership: &str) -> String {
    // A verified read-only membership takes precedence over broad login roles.
    if is_observer_role(membership) {
        return "read_only_observer".to_string();
    }
    if user.is_admin() {
        return "admin".to_string();
    }
    for key in ["growth_role", "role"] {
        if let Some(value) = user.metadata.get(key) {
            let lowered = value.trim().to_ascii_lowercase();
            if matches!(
                lowered.as_str(),
                "vp" | "department_head" | "manager" | "lead" | "read_only_observer" | "observer" | "viewer" | "guest" | "restricted_viewer" | "restricted_manager"
            ) {
                return lowered;
            }
        }
    }
    // Cookie sessions can omit role claims. Only use the authenticated
    // organization membership resolved on the server for the active branch.
    match membership {
        "vp" | "department_head" | "restricted_manager" => membership.to_owned(),
        _ => "manager".to_string(),
    }
}

/// Use only the authenticated user's membership in the active workspace.
pub(super) async fn scoped_actor_role(
    pool: &Arc<DbPool>,
    context_org: Uuid,
    user: &AuthenticatedUser,
) -> Result<String, GrowthPlanError> {
    #[derive(diesel::QueryableByName)]
    struct Membership {
        #[diesel(sql_type = diesel::sql_types::Text)]
        role: String,
    }

    let id = user.user_id;
    let pool = Arc::clone(pool);
    let row = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(GrowthPlanError::database)?;
        diesel::sql_query(
            "SELECT lower(trim(role::text)) AS role FROM user_organizations
             WHERE org_id = $1 AND user_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(context_org)
        .bind::<diesel::sql_types::Uuid, _>(id)
        .get_result::<Membership>(&mut conn)
        .optional()
        .map_err(GrowthPlanError::database)?
        .ok_or_else(|| GrowthPlanError::forbidden("workspace_membership_required"))
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(restrict_actor_role(server_actor_role(user, &row.role), &row.role))
}

fn restrict_actor_role(current: String, membership: &str) -> String {
    let role = membership.trim().to_ascii_lowercase();
    if !is_observer_role(&current) && finance_restricted_for_role(&role) {
        return role;
    }
    current
}

#[cfg(test)]
mod role_tests {
    use super::restrict_actor_role;

    #[test]
    fn membership_only_tightens_growth_plan_access() {
        for (current, membership, expected) in [
            ("manager", " Restricted_Viewer ", "restricted_viewer"),
            ("manager", "restricted_manager", "restricted_manager"),
            ("observer", "restricted_manager", "observer"),
            ("restricted_manager", "viewer", "viewer"),
            ("manager", "admin", "manager"),
            ("viewer", "vp", "viewer"),
        ] {
            assert_eq!(restrict_actor_role(current.to_owned(), membership), expected);
        }
    }
}

pub(super) fn finance_restricted_for_role(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "read_only_observer" | "observer" | "viewer" | "restricted_viewer" | "restricted_manager"
    )
}

/// Replaces stale contribution gaps in `unresolved_inputs` with the current
/// reconciliation questions so an edited split (e.g. Sales lowered to 1.5M)
/// immediately shows the uncovered delta and over-allocation to the caller.
fn contribution_unresolved(
    base: &[UnresolvedInput],
    reconciliation: &ContributionReconciliation,
) -> Vec<UnresolvedInput> {
    let mut unresolved: Vec<UnresolvedInput> = base
        .iter()
        .filter(|input| input.field != "contribution")
        .cloned()
        .collect();
    for gap in reconciliation
        .gaps
        .iter()
        .chain(reconciliation.over_allocations.iter())
        .chain(reconciliation.duplicate_coverage.iter())
    {
        unresolved.push(UnresolvedInput {
            field: "contribution".to_string(),
            reason: gap.reason.clone(),
            material: true,
            question: gap.question.clone().unwrap_or_else(|| {
                "How should the contribution split be reconciled between departments?".to_string()
            }),
            provisional_allowed: true,
        });
    }
    unresolved
}

/// Keeps cascaded department key-result targets in sync when a manager edits a
/// contribution amount, without changing manual objective ownership or state.
fn sync_objective_targets(
    objectives: &mut [ProposedObjective],
    contributions: &[ContributionComponent],
) {
    for objective in objectives.iter_mut() {
        for key_result in objective.key_results.iter_mut() {
            if key_result.metric_type != "currency" {
                continue;
            }
            let Some(contribution_key) = key_result.contribution_key.as_deref() else {
                continue;
            };
            let Some(component) = contributions
                .iter()
                .find(|component| component.item_key == contribution_key)
            else {
                continue;
            };
            if component.kind != ContributionKind::IncrementalRevenue {
                continue;
            }
            key_result.title = match component.amount.as_deref() {
                Some(amount) => format!("{}: {}", component.scope, amount),
                None => component.scope.clone(),
            };
            key_result.target = component.amount.clone();
            key_result.unit = Some(component.currency.clone());
            key_result.owner_id = component.owner_id;
            key_result.attribution_rule = Some(component.attribution_rule.clone());
        }
    }
}

/// Removes monetary detail from a draft view for a restricted viewer while
/// keeping the tree, owners, gaps and attribution rules visible.
fn redact_financial_detail(draft: &mut GrowthPlanDraft) {
    draft.review.restricted_finance = true;
    draft.review.can_edit_revenue = false;
    draft.review.can_edit = false;
    super::money::redact_revenue(&mut draft.revenue);
    draft.reconcile = None;
    draft.intent.original_intent.clone_from(&draft.revenue.metric_label);
    draft.notifications.clear();
    draft.review.notifications.clear();
    for approval in [&mut draft.approval, &mut draft.review.approval].into_iter().flatten() {
        approval.financial_source_revision = None;
    }
    for component in draft.contributions.iter_mut() {
        if component.amount.is_some() {
            component.amount = Some("restricted".to_string());
        }
        component.evidence = None;
    }
    let redact_reconciliation = |reconciliation: &mut ContributionReconciliation| {
        // These display labels embed the supporting amounts as well.
        reconciliation.non_revenue_components.clear();
        reconciliation.target_delta = "restricted".to_string();
        reconciliation.approved_delta = "restricted".to_string();
        reconciliation.allocated_incremental = "restricted".to_string();
        reconciliation.uncovered = "restricted".to_string();
        reconciliation.over_allocated = "restricted".to_string();
        reconciliation.supporting_total = "restricted".to_string();
        for gap in reconciliation
            .gaps
            .iter_mut()
            .chain(reconciliation.over_allocations.iter_mut())
            .chain(reconciliation.duplicate_coverage.iter_mut())
        {
            if gap.amount.is_some() {
                gap.amount = Some("restricted".to_string());
            }
            if gap
                .question
                .as_deref()
                .map(|question| question.chars().any(|character| character.is_ascii_digit()))
                .unwrap_or(false)
            {
                gap.question = Some(
                    "How should the contribution split be reconciled between departments?"
                        .to_string(),
                );
            }
        }
    };
    redact_reconciliation(&mut draft.contribution_reconciliation);
    redact_reconciliation(&mut draft.review.contribution_reconciliation);
    draft.review.revenue = draft.revenue.clone();
    draft.review.financial_calculation = draft.revenue.calculation.clone();
    for input in draft.unresolved_inputs.iter_mut() {
        if input.field == "contribution"
            && input
                .question
                .chars()
                .any(|character| character.is_ascii_digit())
        {
            input.question =
                "How should the contribution split be reconciled between departments?".to_string();
        }
    }
    let mut financial_keys = std::collections::HashSet::new();
    for objective in draft.objectives.iter_mut() {
        for key_result in objective.key_results.iter_mut() {
            if key_result.metric_type != "currency" {
                continue;
            }
            // Generated titles contain both the baseline and the target.
            key_result.title.clone_from(&draft.revenue.metric_label);
            key_result.rationale.clone_from(&draft.revenue.calculation);
            if key_result.target.is_some() {
                key_result.target = Some("restricted".to_string());
            }
            if key_result.baseline.is_some() {
                key_result.baseline = Some("restricted".to_string());
            }
            financial_keys.insert(key_result.item_key.as_str());
        }
    }
    // Older approved revisions can reference a key result since removed
    // from the current draft. The stored drill-down still identifies it.
    let redact_rows = |rows: &mut [ReviewDiffRow]| {
        for row in rows {
            if financial_keys.contains(row.item_key.as_str())
                || (row.app == "goals" && row.drill_down.starts_with("goals:key_result:"))
            {
                row.title = "Restricted key result".to_string();
                row.detail = "restricted".to_string();
            }
        }
    };
    redact_rows(&mut draft.review.diff);
    redact_rows(&mut draft.review.reused_work);
    for rows in draft.review.diff_by_app.values_mut() {
        redact_rows(rows);
    }
    for approval in draft.approval.iter_mut().chain(&mut draft.review.approval) {
        redact_rows(&mut approval.visible_diff);
    }
    draft.review.estimated_costs.clear();
    for initiative in draft.initiatives.iter_mut().chain(&mut draft.review.planned_projects) {
        initiative.budget = None;
        if initiative.expected_impact_low.is_some() {
            initiative.expected_impact_low = Some("restricted".to_string());
        }
        if initiative.expected_impact_high.is_some() {
            initiative.expected_impact_high = Some("restricted".to_string());
        }
    }
}

// Stored reviews describe the author. Never reuse their rights for the reader.
pub(super) fn may_edit_draft(draft: &GrowthPlanDraft, user_id: Uuid, role: &str) -> bool {
    super::review::can_edit_plan(role)
        && !finance_restricted_for_role(role)
        && (is_global_role(role) || !led_unit_ids(draft, user_id).is_empty())
}

pub(super) fn prepare_draft_view(draft: &mut GrowthPlanDraft, role: &str, user_id: Uuid) {
    draft.review.can_edit = may_edit_draft(draft, user_id, role);
    draft.review.can_edit_revenue = draft.review.can_edit && is_global_role(role)
        && !draft.revenue.finance_detail_restricted;
    if finance_restricted_for_role(role) || draft.revenue.finance_detail_restricted
        || (!draft.review.can_edit && draft.created_by != user_id)
    {
        redact_financial_detail(draft);
    }
}

fn is_global_role(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "vp" | "admin" | "executive" | ""
    )
}

/// Department-scoped roles must own at least one org unit and their scope
/// must cover the whole draft for plan-wide approve/publish/reject/cancel
/// actions. Missing led units are denied rather than treated as global.
pub(super) fn require_plan_scope(
    draft: &GrowthPlanDraft,
    user_id: Uuid,
    role: &str,
    reason_without_scope: &str,
) -> Result<(), GrowthPlanError> {
    if is_global_role(role) {
        return Ok(());
    }
    let led = led_unit_ids(draft, user_id);
    if led.is_empty() {
        return Err(GrowthPlanError::forbidden(reason_without_scope));
    }
    if !scope_covers_draft(draft, &led) {
        return Err(GrowthPlanError::forbidden("outside_department_scope"));
    }
    Ok(())
}

// Approval and publication cannot rely on the department tree saved at preview time.
fn verify_current_units(
    conn: &mut PgConnection,
    draft: &GrowthPlanDraft,
) -> Result<(), GrowthPlanError> {
    use okr_org_unit_members as members;

    let units = org_unit_store::load_units(conn, draft.org_id, draft.branch_id)?;
    let members = members::table
        .filter(members::org_id.eq(draft.org_id))
        .filter(members::branch_id.eq(draft.branch_id))
        .load::<OrgUnitMemberRecord>(conn)?;
    let current = super::cascade::build_org_units(&super::cascade::UnitBuildInput {
        units,
        members,
        ..Default::default()
    });
    for saved in draft.org_units.iter().filter(|unit| unit.included) {
        let unchanged = current.iter().any(|unit| {
            unit.id == saved.id
                && unit.parent_id == saved.parent_id
                && unit.lead_user_id == saved.lead_user_id
        });
        if !unchanged {
            return Err(GrowthPlanError::conflict("department_scope_changed", draft.draft_id));
        }
    }
    Ok(())
}

fn led_unit_ids(draft: &GrowthPlanDraft, user_id: Uuid) -> Vec<Uuid> {
    draft
        .org_units
        .iter()
        .filter(|unit| unit.lead_user_id == Some(user_id))
        .map(|unit| unit.id)
        .collect()
}

fn unit_within_roots(draft: &GrowthPlanDraft, roots: &[Uuid], unit_id: Uuid) -> bool {
    let mut current = Some(unit_id);
    let mut visited = Vec::new();
    while let Some(id) = current {
        if roots.contains(&id) {
            return true;
        }
        if visited.contains(&id) {
            return false;
        }
        visited.push(id);
        current = draft
            .org_units
            .iter()
            .find(|unit| unit.id == id)
            .and_then(|unit| unit.parent_id);
    }
    false
}

fn scope_covers_draft(draft: &GrowthPlanDraft, roots: &[Uuid]) -> bool {
    if roots.is_empty() {
        return false;
    }
    let initiatives_ok = draft
        .initiatives
        .iter()
        .filter(|initiative| initiative.included && initiative.excluded_reason.is_none())
        .all(|initiative| {
            initiative.team_ids.is_empty()
                || initiative
                    .team_ids
                    .iter()
                    .all(|unit_id| unit_within_roots(draft, roots, *unit_id))
        });
    let work_ok = draft.work_items.iter().all(|item| {
        item.unit_id
            .map(|unit_id| unit_within_roots(draft, roots, unit_id))
            .unwrap_or(true)
    });
    initiatives_ok && work_ok
}

fn scoped_edit_allowed(
    draft: &GrowthPlanDraft,
    roots: &[Uuid],
    edit: &PlanEditRequest,
) -> bool {
    if let Some(contributions) = edit.contributions.as_ref() {
        if contributions
            .iter()
            .any(|component| !unit_within_roots(draft, roots, component.unit_id))
        {
            return false;
        }
    }
    if let Some(work_items) = edit.work_items.as_ref() {
        if work_items.iter().any(|item| {
            item.unit_id
                .map(|unit_id| !unit_within_roots(draft, roots, unit_id))
                .unwrap_or(false)
        }) {
            return false;
        }
    }
    if let Some(keys) = edit.included_initiative_keys.as_ref() {
        if draft.initiatives.iter().any(|initiative| {
            keys.contains(&initiative.item_key)
                && initiative
                    .team_ids
                    .iter()
                    .any(|unit_id| !unit_within_roots(draft, roots, *unit_id))
        }) {
            return false;
        }
    }
    true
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
            .filter(crate::schema::users::is_active.eq(true))
            .select((crate::schema::users::id, crate::schema::users::username))
            .load(conn)?;
        names.extend(rows);
        members.retain(|member| names.contains_key(&member.user_id));
    }
    let viewer_ids = viewer_ids(conn, user);
    let scope = org_unit_store::load_scope(
        conn,
        org_id,
        branch_id,
        user.user_id,
        &viewer_ids,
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
}

#[derive(Debug, Deserialize)]
pub struct ApproveDraftRequest {
    #[serde(default)]
    pub approver_id: Option<Uuid>,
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
    let parents: HashMap<Uuid, Uuid> = draft
        .org_units
        .iter()
        .filter_map(|unit| unit.parent_id.map(|parent| (unit.id, parent)))
        .collect();
    for unit in draft.org_units.iter_mut() {
        let self_match = matched.contains(&unit.id);
        let child = unit
            .parent_id
            .map(|parent| matched.contains(&parent))
            .unwrap_or(false);
        let ancestor = unit
            .parent_id
            .and_then(|parent| parents.get(&parent))
            .is_some_and(|grandparent| matched.contains(grandparent));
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
    Json(mut request): Json<GrowthPlanDraftRequest>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let actor_role = scoped_actor_role(&pool, org_id, &user).await?;
    let user_id = user.user_id;
    if finance_restricted_for_role(&actor_role)
        && (request.baseline.is_some() || request.revenue.is_some())
    {
        return Err(GrowthPlanError::forbidden("financial_detail_restricted"));
    }
    let parsed = classify_prompt(&request.intent);
    let existing_plan_id = request.plan_id;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let now = Utc::now();
        if request.baseline.as_ref().is_some_and(|base| {
            base.branch_filter.is_some_and(|id| id != branch_id)
                || base.source_kind.as_deref().is_some_and(|kind| kind.trim().eq_ignore_ascii_case("key_result"))
        }) {
            return Err(GrowthPlanError::validation("source_definition_mismatch", "baseline"));
        }
        if let Some(input) = request.revenue.as_mut() {
            if input.source_kind.as_deref() == Some("key_result") && request.baseline.is_some() {
                return Err(GrowthPlanError::validation("conflicting_baseline", "baseline"));
            }
            super::baseline_source::bind(&mut conn, org_id, branch_id, input, request.period.as_deref())?;
        }
        if let Some(plan_id) = existing_plan_id {
            let mut existing = store::load_draft(&mut conn, org_id, branch_id, plan_id)?
                .ok_or_else(|| GrowthPlanError::not_found(plan_id))?;
            if !matches!(parsed.kind, RequestKind::Cancel) {
                super::baseline_source::inspect(&mut conn, &mut existing)?;
            }
            if request.expected_revision.is_some_and(|revision| revision != existing.revision) {
                return Err(GrowthPlanError::conflict("stale_revision", plan_id));
            }
            if matches!(parsed.kind, RequestKind::DetailOnly) {
                if let Some(detail) = parsed.detail_unit.clone().or(request.detail_unit.clone()) {
                    let mut updated = existing;
                    apply_detail_filter(&mut updated, &detail);
                    updated.updated_at = now;
                    prepare_draft_view(&mut updated, &actor_role, user_id);
                    return Ok(updated);
                }
            }
            if matches!(parsed.kind, RequestKind::Cancel) {
                if !may_edit_draft(&existing, user_id, &actor_role) {
                    return Err(GrowthPlanError::forbidden("read_only_observer"));
                }
                require_plan_scope(
                    &existing,
                    user_id,
                    &actor_role,
                    "canceller_without_department_scope",
                )?;
                let mut cancelled = existing;
                cancelled.status = "cancelled".to_string();
                cancelled.publication.cancelled = true;
                if let Some(approval) = cancelled.approval.as_mut() {
                    approval.valid = false;
                    approval.invalidated_reason = Some("plan_cancelled".to_string());
                }
                cancelled.updated_at = now;
                let consent = consent_record(
                    cancelled.draft_id,
                    cancelled.revision,
                    user_id,
                    &actor_role,
                    "cancel",
                    Some("cancel requested"),
                    false,
                    None,
                );
                cancelled.consent_history.push(consent.clone());
                store::save_consent(
                    &mut conn,
                    super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
                    cancelled.draft_id,
                    &consent,
                )?;
                if cancelled.publication.status != "not_started"
                    && !cancelled.publication.idempotency_key.is_empty()
                {
                    store::save_publication(
                        &mut conn,
                        super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
                        &cancelled.publication,
                    )?;
                }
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
            request.existing_projects = super::project_lookup::load_existing_projects(
                &mut conn, org_id, branch_id,
            )?;
            let revision = existing.revision;
            let mut updated = compose_draft(ComposeInput {
                draft_id: existing.draft_id,
                revision,
                org_id,
                branch_id,
                created_by: existing.created_by,
                request: &request,
                prior_revenue: Some(&existing.revenue),
                units,
                members,
                member_names: names,
                existing_objectives,
                restricted_unit_ids: restricted,
                actor_role: &actor_role,
                restricted_finance: existing.revenue.finance_detail_restricted,
                now,
            })?;
            let preserve_edits = existing.edits_preserved
                || existing.approval.as_ref().is_some_and(|approval| approval.valid);
            if preserve_edits {
                updated.contributions = existing.contributions.clone();
                updated.objectives = existing.objectives.clone();
                updated.initiatives = existing.initiatives.clone();
                updated.work_items = existing.work_items.clone();
                updated.assignment_preview = existing.assignment_preview.clone();
                updated.notifications = existing.notifications.clone();
                updated.contribution_reconciliation = reconcile_contributions(
                    updated
                        .revenue
                        .incremental_delta
                        .as_ref()
                        .map(|delta| delta.amount.as_str()),
                    &updated.contributions,
                    &updated.currency,
                );
                updated.unresolved_inputs = contribution_unresolved(
                    &updated.unresolved_inputs,
                    &updated.contribution_reconciliation,
                );
            }
            updated.edits_preserved = existing.edits_preserved;
            updated.consent_history = existing.consent_history;
            updated.approval = existing.approval;
            updated.publication = existing.publication;
            updated.reconcile = existing.reconcile;
            updated.status = existing.status;
            if preserve_edits {
                let notifications = updated.notifications.clone();
                let review = build_review(ReviewSources {
                    draft_id: updated.draft_id,
                    revision: updated.revision,
                    revenue: &updated.revenue,
                    org_units: &updated.org_units,
                    objectives: &updated.objectives,
                    contributions: &updated.contributions,
                    reconciliation: &updated.contribution_reconciliation,
                    initiatives: &updated.initiatives,
                    work_items: &updated.work_items,
                    assignment: &updated.assignment_preview,
                    notifications: &notifications,
                    approval: updated.approval.as_ref(),
                    consent_history: &updated.consent_history,
                    actor_role: &actor_role,
                    revenue_changed: updated.revenue.baseline_changed_from_approved,
                    restricted_finance: updated.revenue.finance_detail_restricted,
                });
                updated.review = review;
            }
            if let Some(approval) = updated.approval.as_mut() {
                if approval.plan_hash != updated.review.plan_hash {
                    approval.valid = false;
                    approval.invalidated_reason =
                        Some("plan_changed_after_approval".to_string());
                }
            }
            updated.review.approval = updated.approval.clone();
            prepare_draft_view(&mut updated, &actor_role, user_id);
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
            parsed.kind.as_str(),
            request.intent.trim().to_ascii_lowercase(),
            intended_period,
            currency
        );
        let draft_id = stable_item_id(Uuid::nil(), &key);
        if let Some(mut existing) = store::load_draft(&mut conn, org_id, branch_id, draft_id)? {
            super::baseline_source::inspect(&mut conn, &mut existing)?;
            if matches!(parsed.kind, RequestKind::DetailOnly) {
                if let Some(detail) = parsed.detail_unit.clone().or(request.detail_unit.clone()) {
                    apply_detail_filter(&mut existing, &detail);
                    prepare_draft_view(&mut existing, &actor_role, user_id);
                    return Ok(existing);
                }
            }
            prepare_draft_view(&mut existing, &actor_role, user_id);
            return Ok(existing);
        }
        let (units, members, names, restricted) =
            load_org_context(&mut conn, org_id, branch_id, &user, user.is_admin())?;
        let existing_objectives = store::load_existing_objectives(&mut conn, org_id, branch_id)?;
        request.existing_projects = super::project_lookup::load_existing_projects(
            &mut conn, org_id, branch_id,
        )?;
        let mut draft = compose_draft(ComposeInput {
            draft_id,
            revision: 1,
            org_id,
            branch_id,
            created_by: user_id,
            request: &request,
            prior_revenue: None,
            units,
            members,
            member_names: names,
            existing_objectives,
            restricted_unit_ids: restricted,
            actor_role: &actor_role,
            restricted_finance: false,
            now,
        })?;
        if matches!(parsed.kind, RequestKind::ReadOnlyRevenueQuery | RequestKind::Cancel)
            || draft.status == "read_only"
            || draft.status == "cancelled"
        {
            prepare_draft_view(&mut draft, &actor_role, user_id);
            return Ok(draft);
        }
        if draft.revenue.baseline.is_some() && !is_global_role(&actor_role) {
            return Err(GrowthPlanError::forbidden("company_revenue_out_of_scope"));
        }
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        prepare_draft_view(&mut draft, &actor_role, user_id);
        Ok(draft)
    })
    .await
    .map_err(|error| GrowthPlanError::database(error))??;
    Ok(Json(draft))
}

pub async fn get_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Query(query): Query<DraftQuery>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let role = scoped_actor_role(&pool, org_id, &user).await?;
    let mut draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        super::baseline_source::inspect(&mut conn, &mut draft)?;
        Ok(draft)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    if let Some(detail) = query.detail_unit.as_deref() {
        apply_detail_filter(&mut draft, detail);
    }
    prepare_draft_view(&mut draft, &role, user.user_id);
    Ok(Json(draft))
}

pub async fn update_growth_plan_draft(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(draft_id): Path<Uuid>,
    Json(mut edit): Json<PlanEditRequest>,
) -> Result<Json<GrowthPlanDraft>, GrowthPlanError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let role = scoped_actor_role(&pool, org_id, &user).await?;
    let user_id = user.user_id;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if !super::review::can_edit_plan(&role) || finance_restricted_for_role(&role) {
            return Err(GrowthPlanError::forbidden("read_only_observer"));
        }
        if let Some(expected) = edit.expected_revision {
            if expected != draft.revision {
                return Err(GrowthPlanError::conflict("stale_revision", draft_id));
            }
        }
        let has_edits = edit.revenue.is_some()
            || edit.contributions.is_some()
            || edit.included_initiative_keys.is_some()
            || edit.work_items.is_some();
        if !has_edits {
            let mut view = draft;
            if let Some(detail) = edit.detail_unit.as_deref() {
                apply_detail_filter(&mut view, detail);
            }
            prepare_draft_view(&mut view, &role, user_id);
            return Ok(view);
        }
        if !is_global_role(&role) {
            let roots = led_unit_ids(&draft, user_id);
            if roots.is_empty() {
                return Err(GrowthPlanError::forbidden("editor_without_department_scope"));
            }
            if !scoped_edit_allowed(&draft, &roots, &edit) {
                return Err(GrowthPlanError::forbidden("outside_department_scope"));
            }
            if edit.revenue.is_some() {
                return Err(GrowthPlanError::forbidden("company_revenue_out_of_scope"));
            }
        }
        let previous_revision = draft.revision;
        let old_revenue = draft.revenue.clone();
        if let Some(revenue_input) = edit.revenue.as_mut() {
            if revenue_input.currency.as_ref().is_some_and(|c| c != &draft.currency)
                || revenue_input.period.as_ref().is_some_and(|p| p != &draft.period)
            {
                return Err(GrowthPlanError::validation("plan_scope_mismatch", "revenue"));
            }
            super::baseline_source::bind(&mut conn, org_id, branch_id, revenue_input, Some(&draft.period))?;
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
            draft.unresolved_inputs.retain(|item| {
                !old_revenue.unresolved.iter().any(|old| old.field == item.field && old.reason == item.reason)
                    && !(item.reason == "comparison_period_ambiguous" && revenue.comparison_period.is_some())
                    && !(item.reason == "metric_ambiguous" && revenue_input.metric.is_some())
            });
            draft.unresolved_inputs.extend(revenue.unresolved.iter().cloned());
            draft.intent.unresolved_inputs.retain(|item| {
                !(item.reason == "comparison_period_ambiguous" && revenue.comparison_period.is_some())
                    && !(item.reason == "metric_ambiguous" && revenue_input.metric.is_some())
            });
            draft.intent.comparison_period.clone_from(&revenue.comparison_period);
            draft.intent.metric.clone_from(&revenue.metric);
            for objective in &mut draft.objectives {
                for kr in &mut objective.key_results {
                    if kr.item_key == "kr:company:revenue" {
                        kr.baseline = revenue.baseline.as_ref().map(|m| m.amount.clone());
                        kr.target = revenue.absolute_target.as_ref().map(|m| m.amount.clone());
                        kr.unit = Some(revenue.currency.clone());
                        kr.rationale.clone_from(&revenue.calculation);
                        kr.title = format!("{} target {} (baseline {})", revenue.metric_label,
                            kr.target.as_deref().unwrap_or("pending"),
                            kr.baseline.as_deref().unwrap_or("pending"));
                    }
                }
            }
            draft.revenue = revenue;
            let changed = old_revenue.baseline.as_ref().map(|v| v.minor_units)
                != draft.revenue.baseline.as_ref().map(|v| v.minor_units)
                || old_revenue.source_revision != draft.revenue.source_revision
                || old_revenue.metric != draft.revenue.metric;
            if draft.approval.is_some() && (changed || old_revenue.baseline_changed_from_approved) {
                draft.revenue.baseline_changed_from_approved = true;
                draft.revenue.historical_change_note = if changed {
                    Some(format!("Previous baseline: {} {}. Review the new commitment.",
                        old_revenue.currency,
                        old_revenue.baseline.as_ref().map_or("pending", |v| v.amount.as_str())))
                } else {
                    old_revenue.historical_change_note.clone()
                };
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
            draft.unresolved_inputs = contribution_unresolved(
                &draft.unresolved_inputs,
                &draft.contribution_reconciliation,
            );
        }
        if let Some(contributions) = edit.contributions.as_ref() {
            draft.contributions = contributions.clone();
            sync_objective_targets(&mut draft.objectives, &draft.contributions);
            draft.contribution_reconciliation = reconcile_contributions(
                draft
                    .revenue
                    .incremental_delta
                    .as_ref()
                    .map(|delta| delta.amount.as_str()),
                &draft.contributions,
                &draft.currency,
            );
            draft.unresolved_inputs = contribution_unresolved(
                &draft.unresolved_inputs,
                &draft.contribution_reconciliation,
            );
            draft.edits_preserved = true;
        }
        if let Some(keys) = edit.included_initiative_keys.as_ref() {
            super::publish::apply_subset_selection(&mut draft, keys);
            draft.unresolved_inputs = contribution_unresolved(
                &draft.unresolved_inputs,
                &draft.contribution_reconciliation,
            );
            draft.edits_preserved = true;
        }
        if let Some(work_items) = edit.work_items.as_ref() {
            draft.work_items = work_items.clone();
            draft.edits_preserved = true;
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
        let mut view = draft;
        if let Some(detail) = edit.detail_unit.as_deref() {
            apply_detail_filter(&mut view, detail);
        }
        prepare_draft_view(&mut view, &role, user_id);
        Ok(view)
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
    let role = scoped_actor_role(&pool, org_id, &user).await?;
    let draft = tokio::task::spawn_blocking(move || -> Result<GrowthPlanDraft, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        super::baseline_source::inspect(&mut conn, &mut draft)?;
        Ok(draft)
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
    let mut review = review;
    review.can_edit = may_edit_draft(&draft, user.user_id, &role);
    if finance_restricted_for_role(&role) || draft.revenue.finance_detail_restricted
        || (!review.can_edit && draft.created_by != user.user_id)
    {
        let mut carrier = draft.clone();
        carrier.review = review;
        redact_financial_detail(&mut carrier);
        review = carrier.review;
    }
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
    let role = scoped_actor_role(&pool, org_id, &user).await?;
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
        if draft.status == "cancelled" || draft.status == "rejected" {
            return Err(GrowthPlanError::conflict("plan_not_publishable", draft_id));
        }
        if is_observer_role(&role) || finance_restricted_for_role(&role) {
            return Err(GrowthPlanError::forbidden("observer_cannot_approve"));
        }
        if let Some(claimed) = request.approver_id {
            if claimed != user_id {
                return Err(GrowthPlanError::forbidden("approver_must_be_current_user"));
            }
        }
        let led = led_unit_ids(&draft, user_id);
        verify_current_units(&mut conn, &draft)?;
        let (unit_scope, approver_unit) = if is_global_role(&role) {
            (None, None)
        } else {
            if led.is_empty() {
                return Err(GrowthPlanError::forbidden("approver_without_department_scope"));
            }
            if !scope_covers_draft(&draft, &led) {
                return Err(GrowthPlanError::forbidden("out_of_department_scope"));
            }
            (Some(led[0]), Some(led[0]))
        };
        super::baseline_source::require_current(&mut conn, &mut draft)?;
        let fresh_review = build_review(ReviewSources {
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
        let approval = bind_approval_scoped(
            draft_id,
            draft.revision,
            user_id,
            &role,
            request.note.as_deref(),
            request.expected_revision,
            &fresh_review.plan_hash,
            &fresh_review.diff,
            unit_scope,
            approver_unit,
            draft.revenue.source_revision.clone(),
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
        prepare_draft_view(&mut draft, &role, user_id);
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
    let role = scoped_actor_role(&pool, org_id, &user).await?;
    let user_id = user.user_id;
    let result = tokio::task::spawn_blocking(move || -> Result<PublishResponse, GrowthPlanError> {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        let mut draft = store::load_draft(&mut conn, org_id, branch_id, draft_id)?
            .ok_or_else(|| GrowthPlanError::not_found(draft_id))?;
        if is_observer_role(&role) || finance_restricted_for_role(&role) {
            return Err(GrowthPlanError::forbidden("observer_cannot_publish"));
        }
        require_plan_scope(
            &draft,
            user_id,
            &role,
            "publisher_without_department_scope",
        )?;
        verify_current_units(&mut conn, &draft)?;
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
    .map_err(GrowthPlanError::database)?;
    botproject::sync_registered_services_from_db().await;
    let response = result?;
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
    let role = scoped_actor_role(&pool, org_id, &user).await?;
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
        if !may_edit_draft(&draft, user_id, &role) {
            return Err(GrowthPlanError::forbidden("read_only_observer"));
        }
        require_plan_scope(
            &draft,
            user_id,
            &role,
            "rejector_without_department_scope",
        )?;
        let rejected_keys = reject_branch(
            &mut draft,
            &request.branch_key,
            request.reason.as_deref(),
        );
        if rejected_keys.is_empty() {
            return Err(GrowthPlanError::not_found(draft_id));
        }
        draft.revision = draft.revision.saturating_add(1);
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
        prepare_draft_view(&mut draft, &role, user_id);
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
    let role = scoped_actor_role(&pool, org_id, &user).await?;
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
        if !may_edit_draft(&draft, user_id, &role) {
            return Err(GrowthPlanError::forbidden("read_only_observer"));
        }
        require_plan_scope(&draft, user_id, &role, "canceller_without_department_scope")?;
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
        if draft.publication.status != "not_started"
            && !draft.publication.idempotency_key.is_empty()
        {
            store::save_publication(
                &mut conn,
                super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
                &draft.publication,
            )?;
        }
        store::save_draft(
            &mut conn,
            super::activity::ActivityContext::new(org_id, bot_id, branch_id, user_id),
            &draft,
        )?;
        prepare_draft_view(&mut draft, &role, user_id);
        Ok(draft)
    })
    .await
    .map_err(GrowthPlanError::database)??;
    Ok(Json(draft))
}

#[cfg(test)]
mod membership_tests {
    use super::*;

    #[test]
    fn verified_membership_supplies_missing_session_role() {
        let user = AuthenticatedUser::new(Uuid::nil(), "reviewer".into());
        assert_eq!(server_actor_role(&user, "vp"), "vp");
        assert_eq!(server_actor_role(&user, "department_head"), "department_head");
        assert_eq!(server_actor_role(&user, "member"), "manager");
        assert_eq!(server_actor_role(&user, "admin"), "manager");
        let viewer = user.with_metadata("growth_role", "viewer");
        assert_eq!(server_actor_role(&viewer, "vp"), "viewer");
    }

    #[test]
    fn read_only_membership_overrides_session_role() {
        let user = AuthenticatedUser::new(Uuid::nil(), "reviewer".into())
            .with_metadata("growth_role", "vp");
        for membership in ["viewer", "guest", "observer"] {
            let role = server_actor_role(&user, membership);
            assert!(finance_restricted_for_role(&role));
            assert!(!super::super::review::can_edit_plan(&role));
        }
        assert_eq!(server_actor_role(&user, "member"), "vp");
    }
}
