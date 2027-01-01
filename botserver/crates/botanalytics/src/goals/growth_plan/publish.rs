//! Idempotent publication across Goals, Project and Tasks (#4297).
//!
//! Every item has a stable plan item key and deterministic id. The durable
//! publication record is saved after each item, so a double click, lost
//! response or crash after objectives/projects and before tasks resumes only
//! the missing items. Pre-existing, shared or edited work is never deleted.

use super::activity::ActivityContext;
use super::cascade::{reconcile_contributions, stable_item_id};
use super::review::{
    build_notifications, can_edit_plan, draft_plan_hash, is_observer_role, plan_hash,
    revalidate_approval,
};
use super::store;
use super::types::*;
use super::*;
use chrono::{DateTime, NaiveDate, Utc};
use diesel::sql_types::{Nullable, Text, Timestamptz, Uuid as SqlUuid};
use diesel::PgConnection;

fn date_to_utc(date: NaiveDate) -> Option<DateTime<Utc>> {
    date.and_hms_opt(0, 0, 0)
        .map(|naive| DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc))
}

/// Resolves the Project id a task may link to. Non-standalone tasks require
/// the actual project created/reused by this publication; never fall back to
/// the initiative id when project creation failed or was skipped.
pub(crate) fn resolve_task_project_id(
    standalone_allowed: bool,
    initiative_item_key: Option<&str>,
    created_ids: &std::collections::BTreeMap<String, Uuid>,
) -> Result<Option<Uuid>, GoalsError> {
    if standalone_allowed {
        return Ok(None);
    }
    let Some(initiative_key) = initiative_item_key else {
        return Ok(None);
    };
    let project_item_key = format!("project:{initiative_key}");
    created_ids
        .get(&project_item_key)
        .copied()
        .map(Some)
        .ok_or_else(|| GoalsError::NotFound(format!("project_not_created:{initiative_key}")))
}

/// Server-side revalidation flags. Client-provided flags can only narrow the
/// server result, never turn an invalid input valid.
pub(crate) fn resolve_revalidation_flags(
    input: Option<&RevalidationInput>,
    actor_role: &str,
    membership_ok: bool,
    project_dates_ok: bool,
    availability_ok: bool,
) -> (bool, bool, bool, bool) {
    let role_ok = can_edit_plan(actor_role)
        && !is_observer_role(actor_role)
        && input.and_then(|value| value.role_valid).unwrap_or(true);
    let membership = membership_ok
        && input.and_then(|value| value.unit_membership_valid).unwrap_or(true);
    let dates = project_dates_ok
        && input.and_then(|value| value.project_dates_valid).unwrap_or(true);
    let availability = availability_ok
        && input.and_then(|value| value.availability_valid).unwrap_or(true);
    (role_ok, membership, dates, availability)
}

fn refresh_review_after_scope_change(draft: &mut GrowthPlanDraft, actor_role: &str) {
    let notifications = draft.notifications.clone();
    draft.review = review::build_review(review::ReviewSources {
        draft_id: draft.draft_id,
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
        actor_role,
        revenue_changed: draft.revenue.baseline_changed_from_approved,
        restricted_finance: draft.revenue.finance_detail_restricted,
    });
}

pub fn publication_idempotency_key(
    draft_id: Uuid,
    revision: u32,
    subset_keys: Option<&[String]>,
) -> String {
    let mut keys: Vec<String> = subset_keys
        .map(|values| values.iter().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    keys.dedup();
    let subset_hash = if keys.is_empty() {
        "full".to_string()
    } else {
        plan_hash(&keys)
    };
    format!("growth-plan:{draft_id}:rev{revision}:{subset_hash}")
}

pub fn prepare_publication_items(
    draft: &GrowthPlanDraft,
    subset_keys: Option<&[String]>,
) -> Vec<PublishedItem> {
    let wanted: Option<std::collections::HashSet<&str>> =
        subset_keys.map(|keys| keys.iter().map(String::as_str).collect());
    let includes = |keys: &[String]| -> bool {
        match &wanted {
            None => true,
            Some(wanted) => keys.iter().any(|key| wanted.contains(key.as_str())),
        }
    };
    let initiative_included = |key: &str| -> bool {
        draft
            .initiatives
            .iter()
            .any(|item| item.item_key == key && item.included && item.excluded_reason.is_none())
    };
    // The review checkboxes name initiatives. Include their goal ancestors
    // so that the subset never contains tasks pointing at uncreated goals.
    let mut required = std::collections::HashSet::new();
    if wanted.is_some() {
        for initiative in &draft.initiatives {
            if initiative_included(&initiative.item_key)
                && includes(std::slice::from_ref(&initiative.item_key))
            {
                required.extend(initiative.key_result_keys.iter().cloned());
            }
        }
        for work in &draft.work_items {
            if work.initiative_key.as_ref().is_some_and(|key|
                initiative_included(key) && includes(std::slice::from_ref(key)))
            {
                required.extend(work.key_result_key.iter().cloned());
            }
        }
        loop {
            let count = required.len();
            for objective in &draft.objectives {
                if required.contains(&objective.item_key)
                    || objective.key_results.iter().any(|kr| required.contains(&kr.item_key))
                {
                    required.extend(objective.parent_key.iter().cloned());
                }
            }
            if count == required.len() {
                break;
            }
        }
    }
    let mut items = Vec::new();
    for objective in &draft.objectives {
        if objective.state == "excluded" {
            continue;
        }
        let objective_keys = std::iter::once(objective.item_key.clone())
            .chain(objective.key_results.iter().map(|kr| kr.item_key.clone()))
            .collect::<Vec<_>>();
        let selected = includes(&objective_keys) || objective_keys.iter().any(|key| required.contains(key));
        if !selected {
            continue;
        }
        let reused = objective.state == "reuse";
        items.push(PublishedItem {
            item_key: format!("goal:{}", objective.item_key),
            app: "goals".to_string(),
            stable_id: objective.id,
            title: objective.title.clone(),
            status: if reused { "reused".to_string() } else { "pending".to_string() },
            created_id: if reused { objective.reused_objective_id.or(Some(objective.id)) } else { None },
            error: None,
            attempts: 0,
            owner_id: objective.owner_id,
            linked_keys: objective_keys,
            pre_existing: reused,
            skipped: false,
        });
    }
    for initiative in &draft.initiatives {
        if !initiative.included || initiative.excluded_reason.is_some() {
            continue;
        }
        if wanted.is_some() && !includes(&[initiative.item_key.clone()]) {
            continue;
        }
        if initiative.kind == "simple_task" {
            continue;
        }
        let reused = matches!(initiative.kind.as_str(), "reuse_existing" | "extend_existing")
            || initiative.existing_project_id.is_some();
        items.push(PublishedItem {
            item_key: format!("project:{}", initiative.item_key),
            app: "project".to_string(),
            stable_id: initiative.initiative_id,
            title: initiative.title.clone(),
            status: if reused { "reused".to_string() } else { "pending".to_string() },
            created_id: if reused { initiative.existing_project_id.or(Some(initiative.initiative_id)) } else { None },
            error: None,
            attempts: 0,
            owner_id: initiative.accountable_sponsor_id,
            linked_keys: initiative.key_result_keys.clone(),
            pre_existing: reused,
            skipped: false,
        });
    }
    for item in &draft.work_items {
        let selected = match &item.initiative_key {
            Some(key) => initiative_included(key) && (wanted.is_none() || includes(&[key.clone()]) || includes(&[item.item_key.clone()])),
            None => true,
        };
        if !selected {
            continue;
        }
        if wanted.is_some() && !includes(&[item.item_key.clone()]) {
            // A subset may name an initiative key; keep its child tasks.
            let via_initiative = item
                .initiative_key
                .as_deref()
                .map(|key| includes(&[key.to_string()]))
                .unwrap_or(false);
            if !via_initiative {
                continue;
            }
        }
        let goal_id = item.key_result_key.as_ref().and_then(|key| {
            draft.objectives.iter().find_map(|objective| {
                if objective
                    .key_results
                    .iter()
                    .any(|kr| &kr.item_key == key)
                {
                    Some(objective.id)
                } else {
                    None
                }
            })
        });
        let reused = item.linked_task_id.is_some();
        items.push(PublishedItem {
            item_key: format!("task:{}", item.item_key),
            app: "tasks".to_string(),
            stable_id: item.stable_task_id,
            title: item.title.clone(),
            status: if reused { "reused".to_string() } else { "pending".to_string() },
            created_id: item.linked_task_id.or(if reused { Some(item.stable_task_id) } else { None }),
            error: None,
            attempts: 0,
            owner_id: item
                .assignment
                .as_ref()
                .map(|assignment| assignment.user_id)
                .or(item.accountable_owner_id),
            linked_keys: item
                .initiative_key
                .clone()
                .into_iter()
                .chain(item.key_result_key.clone())
                .chain(goal_id.map(|id| format!("goal:{id}")))
                .collect(),
            pre_existing: reused,
            skipped: false,
        });
    }
    items
}

/// Keeps only contribution components that are still attributable to an
/// included initiative, then recomputes every uncovered/duplicate gap.
fn recompute_contributions_for_included(draft: &mut GrowthPlanDraft) {
    let included: Vec<&InitiativeProposal> = draft
        .initiatives
        .iter()
        .filter(|initiative| initiative.included && initiative.excluded_reason.is_none())
        .collect();
    let linked_keys: std::collections::HashSet<&str> = included
        .iter()
        .filter_map(|initiative| initiative.financial_attribution_key.as_deref())
        .collect();
    let has_explicit_links = !linked_keys.is_empty();
    let contributions_match_links = has_explicit_links
        && draft
            .contributions
            .iter()
            .any(|component| linked_keys.contains(component.item_key.as_str()));
    let active_components: Vec<ContributionComponent> = draft
        .contributions
        .iter()
        .filter(|component| {
            if contributions_match_links {
                // Sales owns the financial attribution of a shared pipeline.
                // Keep Marketing's indicator visible while the work is selected.
                linked_keys.contains(component.item_key.as_str())
                    || (!component.kind.counts_toward_revenue()
                        && included.iter().any(|initiative| {
                            component.shared_initiative_key.as_ref() == Some(&initiative.item_key)
                                && initiative.team_ids.contains(&component.unit_id)
                        }))
            } else {
                included
                    .iter()
                    .any(|initiative| initiative.team_ids.contains(&component.unit_id))
            }
        })
        .cloned()
        .collect();
    // Never credit excluded work just because none of the remaining units match.
    draft.contribution_reconciliation = reconcile_contributions(
        Some(
            draft
                .revenue
                .incremental_delta
                .as_ref()
                .map(|delta| delta.amount.as_str())
                .unwrap_or("0.00"),
        ),
        &active_components,
        &draft.currency,
    );
}

pub fn apply_subset_selection(
    draft: &mut GrowthPlanDraft,
    subset_keys: &[String],
) -> Vec<String> {
    let excluded = super::initiatives::retain_selected_initiatives(&mut draft.initiatives, subset_keys);
    recompute_contributions_for_included(draft);
    excluded
}

/// Rejects one branch by key/title, excludes its dependent initiatives and
/// work, and recomputes the uncovered financial gap.
pub fn reject_branch(
    draft: &mut GrowthPlanDraft,
    branch_key: &str,
    reason: Option<&str>,
) -> Vec<String> {
    let key = branch_key.trim();
    let mut rejected = Vec::new();
    if key.is_empty() {
        return rejected;
    }
    let reason_text = reason
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("rejected_branch")
        .to_string();
    for initiative in draft.initiatives.iter_mut() {
        if initiative.item_key == key
            || initiative.title.eq_ignore_ascii_case(key)
            || initiative.initiative_id.to_string() == key
        {
            initiative.included = false;
            initiative.excluded_reason = Some(reason_text.clone());
            rejected.push(initiative.item_key.clone());
        }
    }
    for work in draft.work_items.iter_mut() {
        if let Some(initiative_key) = work.initiative_key.as_deref() {
            if rejected.iter().any(|key| key == initiative_key) {
                work.unassigned_reason = Some(reason_text.clone());
            }
        }
    }
    for objective in draft.objectives.iter_mut() {
        if objective.item_key == key || objective.title.eq_ignore_ascii_case(key) {
            objective.state = "excluded".to_string();
            rejected.push(objective.item_key.clone());
        }
    }
    recompute_contributions_for_included(draft);
    rejected
}

fn membership_still_valid(draft: &GrowthPlanDraft) -> bool {
    if draft.org_units.is_empty() {
        return true;
    }
    draft.work_items.iter().all(|item| match item.unit_id {
        Some(unit_id) => draft
            .org_units
            .iter()
            .any(|unit| unit.id == unit_id && unit.included && !unit.restricted),
        None => true,
    })
}

fn project_dates_valid(draft: &GrowthPlanDraft) -> bool {
    draft
        .initiatives
        .iter()
        .filter(|initiative| initiative.included && initiative.excluded_reason.is_none())
        .all(|initiative| match (initiative.start_date, initiative.finish_date) {
            (Some(start), Some(finish)) => start <= finish,
            _ => true,
        })
}

fn availability_still_valid(draft: &GrowthPlanDraft) -> bool {
    super::assign::fits_capacity(&draft.assignment_preview)
}

fn validate_approval_for_publish(
    conn: &mut PgConnection,
    draft: &mut GrowthPlanDraft,
    request: &PublishRequest,
    actor_role: &str,
) -> Result<(), GrowthPlanError> {
    let Some(approval) = draft.approval.as_ref() else {
        return Err(GrowthPlanError::conflict(
            "approval_required",
            draft.draft_id,
        ));
    };
    let mut checked = approval.clone();
    let current_hash = draft_plan_hash(draft);
    let current_diff_hash = review::diff_hash(&draft.review.diff);
    if checked.bound_revision != draft.revision {
        checked.valid = false;
        checked.invalidated_reason = Some("approval_bound_to_stale_revision".to_string());
    } else if !checked.valid {
        if checked.invalidated_reason.is_none() {
            checked.invalidated_reason = Some("approval_invalidated".to_string());
        }
    } else if checked.plan_hash != current_hash || checked.diff_hash != current_diff_hash {
        checked.valid = false;
        checked.invalidated_reason = Some("approval_invalidated_plan_changed".to_string());
    }
    if !checked.valid {
        let reason = checked
            .invalidated_reason
            .clone()
            .unwrap_or_else(|| "approval_invalidated".to_string());
        draft.approval = Some(checked);
        return Err(GrowthPlanError::conflict(&reason, draft.draft_id));
    }
    let input = request.revalidate.as_ref();
    // The stored financial source revision is authoritative; a client cannot
    // supply a matching revision to bypass a changed source.
    let revenue = &draft.revenue;
    if revenue.provisional || revenue.stale_source
        || revenue.unresolved.iter().any(|item| item.material)
        || (revenue.source_kind == "manual"
            && (revenue.baseline_provenance.is_none()
                || revenue.source_revision.as_deref().is_none_or(|value| value.trim().is_empty())
                || !super::money::source_freshness(revenue.as_of, Utc::now(), None).0))
    {
        return Err(GrowthPlanError::conflict("baseline_review_required", draft.draft_id));
    }
    let current_source_revision = draft.revenue.source_revision.clone();
    let approved_source_revision = checked.financial_source_revision.clone();
    let (roles_ok, membership_ok, dates_ok, availability_ok) = resolve_revalidation_flags(
        input,
        actor_role,
        membership_still_valid(draft) && super::live_membership::valid(conn, draft)?,
        project_dates_valid(draft)
            && super::project_lookup::reused_project_dates_valid(conn, draft)?,
        availability_still_valid(draft) && super::live_capacity::valid(conn, draft)?,
    );
    let valid = revalidate_approval(
        &mut checked,
        draft.revision,
        &current_hash,
        current_source_revision.as_deref(),
        approved_source_revision.as_deref(),
        roles_ok,
        membership_ok,
        dates_ok,
        availability_ok,
    );
    if !valid {
        let reason = checked
            .invalidated_reason
            .clone()
            .unwrap_or_else(|| "approval_invalidated".to_string());
        draft.approval = Some(checked);
        return Err(GrowthPlanError::conflict(&reason, draft.draft_id));
    }
    // A valid approval is also re-bound to the verified current input state.
    checked.valid = true;
    checked.invalidated_reason = None;
    draft.approval = Some(checked);
    Ok(())
}

fn apply_goal_item(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &GrowthPlanDraft,
    item: &PublishedItem,
    created_ids: &std::collections::BTreeMap<String, Uuid>,
) -> Result<(Uuid, bool), GoalsError> {
    let objective_key = item
        .item_key
        .strip_prefix("goal:")
        .unwrap_or(&item.item_key);
    let Some(objective) = draft
        .objectives
        .iter()
        .find(|objective| objective.item_key == objective_key)
    else {
        return Err(GoalsError::NotFound(format!("objective_not_found:{objective_key}")));
    };
    if objective.state == "reuse" {
        return Ok((
            objective.reused_objective_id.unwrap_or(objective.id),
            true,
        ));
    }
    let parent_id = objective.parent_key.as_ref().map(|key| {
        created_ids.get(&format!("goal:{key}")).copied()
            .ok_or_else(|| GoalsError::NotFound("goal_not_created".to_string()))
    }).transpose()?;
    let now = Utc::now();
    let (department_id, team_id) = match objective.level.as_str() {
        "department" => (objective.unit_id, None),
        "team" => (
            objective.unit_id.and_then(|team_id| {
                draft
                    .org_units
                    .iter()
                    .find(|unit| unit.id == team_id)
                    .and_then(|unit| unit.parent_id)
            }),
            objective.unit_id,
        ),
        _ => (None, None),
    };
    let record = ObjectiveRecord {
        id: objective.id,
        org_id: context.org_id,
        bot_id: context.bot_id,
        owner_id: objective.owner_id.unwrap_or(context.user_id),
        parent_id,
        title: objective.title.clone(),
        description: Some(objective.rationale.clone()),
        period: objective.period.clone(),
        period_start: draft.revenue.target_window_start,
        period_end: draft.revenue.target_window_end,
        status: "draft".to_string(),
        progress: BigDecimal::from(0),
        visibility: objective.visibility.clone(),
        weight: BigDecimal::from(1),
        tags: vec![Some(format!("growth-plan:{}", draft.draft_id))],
        created_at: now,
        updated_at: now,
        branch_id: context.branch_id,
        archived_at: None,
        level: objective.level.clone(),
        department_id,
        team_id,
    };
    let inserted = diesel::insert_into(okr_objectives::table)
        .values(&record)
        .on_conflict_do_nothing()
        .execute(conn)?;
    let _ = inserted;
    let objective_id = objective.id;
    for key_result in &objective.key_results {
            let kr_id = stable_item_id(draft.draft_id, &key_result.item_key);
            let start_value = key_result
                .baseline
                .as_deref()
                .and_then(|raw| raw.parse::<BigDecimal>().ok())
                .unwrap_or_else(|| BigDecimal::from(0));
            let target_value = key_result
                .target
                .as_deref()
                .and_then(|raw| raw.parse::<BigDecimal>().ok())
                .unwrap_or_else(|| start_value.clone());
            let kr = KeyResultRecord {
                id: kr_id,
                org_id: context.org_id,
                bot_id: context.bot_id,
                objective_id,
                owner_id: key_result.owner_id.unwrap_or(record.owner_id),
                title: key_result.title.clone(),
                description: Some(key_result.rationale.clone()),
                metric_type: key_result.metric_type.clone(),
                start_value: start_value.clone(),
                target_value,
                current_value: start_value,
                unit: key_result.unit.clone(),
                weight: BigDecimal::from(1),
                status: "not_started".to_string(),
                due_date: draft.revenue.target_window_end,
                scoring_type: "linear".to_string(),
                created_at: now,
                updated_at: now,
                branch_id: context.branch_id,
            };
            diesel::insert_into(okr_key_results::table)
                .values(&kr)
                .on_conflict_do_nothing()
                .execute(conn)?;
    }
    Ok((objective_id, false))
}

/// Creates one stable Project app record through the durable `project_snapshots`
/// merge. Existing stable ids are skipped with ON CONFLICT DO NOTHING semantics
/// so retries never overwrite edited or pre-existing work.
fn apply_project_item(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &GrowthPlanDraft,
    item: &PublishedItem,
) -> Result<(Uuid, bool), GoalsError> {
    let key = item
        .item_key
        .strip_prefix("project:")
        .unwrap_or(&item.item_key);
    let Some(initiative) = draft
        .initiatives
        .iter()
        .find(|initiative| initiative.item_key == key)
    else {
        // Never turn a missing source proposal into a successful publication
        // item. A retry must keep this item resumable and must not let a
        // dependent task link to a project id that was never persisted.
        return Err(GoalsError::NotFound(format!(
            "initiative_not_found:{key}"
        )));
    };
    if initiative.existing_project_id.is_some()
        || matches!(initiative.kind.as_str(), "reuse_existing" | "extend_existing")
    {
        return Ok((
            initiative.existing_project_id.unwrap_or(item.stable_id),
            true,
        ));
    }
    let today = Utc::now().date_naive();
    let start_date = initiative
        .start_date
        .or(draft.revenue.target_window_start)
        .unwrap_or(today);
    let end_date = initiative.finish_date;
    let owner = initiative
        .accountable_sponsor_id
        .unwrap_or(context.user_id);
    let mut settings = botproject::ProjectSettings::default();
    settings.currency = draft.currency.clone();
    settings.source_kind = Some("growth_plan".to_string());
    settings.source_plan_id = Some(draft.draft_id.to_string());
    settings.import_key = Some(format!("growth-plan:{}:{}", draft.draft_id, initiative.item_key));
    let now = Utc::now();
    let project = botproject::Project {
        id: initiative.initiative_id,
        organization_id: context.org_id,
        name: initiative.title.clone(),
        description: Some(format!(
            "{} | why: {} | scope: {} | assumptions: {} | attribution: {}",
            initiative.match_explanation,
            initiative.why_needed,
            initiative.scope,
            initiative.assumptions.join("; "),
            initiative
                .financial_attribution_key
                .clone()
                .unwrap_or_else(|| "unattributed".to_string())
        )),
        start_date,
        end_date,
        status: botproject::ProjectStatus::Planning,
        owner_id: owner,
        created_at: now,
        updated_at: now,
        settings,
        revision: 1,
        status_date: None,
        baselines: Vec::new(),
        reporting_publications: Vec::new(),
        revision_rollbacks: Vec::new(),
    };
    let outcome = botproject::merge_published_items(
        conn,
        context.org_id,
        std::slice::from_ref(&project),
        &[],
    )
    .map_err(|error| GoalsError::Database(error.to_string()))?;
    // A stable ID already in the snapshot belongs to a previous write.
    // Preserve its edits and report reuse even if its checkpoint was lost.
    Ok(project_merge_result(initiative.initiative_id, &outcome))
}

pub(crate) fn project_merge_result(
    project_id: Uuid,
    outcome: &botproject::PublishedMergeOutcome,
) -> (Uuid, bool) {
    (project_id, !outcome.inserted_projects.contains(&project_id))
}

fn insert_entity_link(
    conn: &mut PgConnection,
    org_id: Uuid,
    source_kind: &str,
    source_id: &str,
    source_title: &str,
    target_kind: &str,
    target_id: &str,
    target_title: &str,
    created_by: Uuid,
) -> Result<(), GoalsError> {
    let sql = "INSERT INTO entity_links \
         (org_id, source_kind, source_id, source_title, target_kind, target_id, target_title, created_by) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (org_id, source_kind, source_id, target_kind, target_id) DO NOTHING";
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .bind::<Text, _>(source_kind)
        .bind::<Text, _>(source_id)
        .bind::<Text, _>(source_title)
        .bind::<Text, _>(target_kind)
        .bind::<Text, _>(target_id)
        .bind::<Text, _>(target_title)
        .bind::<SqlUuid, _>(created_by)
        .execute(conn)?;
    Ok(())
}

pub(super) fn publication_dependencies(
    draft: &GrowthPlanDraft,
    work: &WorkItemProposal,
    selected: &[PublishedItem],
) -> (Vec<Uuid>, Vec<botproject::TaskDependency>) {
    let mut tasks = Vec::new();
    let mut activities = Vec::new();
    for key in &work.predecessor_keys {
        let Some(parent) = draft.work_items.iter().find(|p| &p.item_key == key) else {
            continue;
        };
        let Some(item) = selected.iter().find(|item| {
            !item.skipped && item.app == "tasks" && item.stable_id == parent.stable_task_id
        }) else {
            continue;
        };
        let id = item.created_id.unwrap_or(item.stable_id);
        if id == work.stable_task_id || tasks.contains(&id) {
            continue;
        }
        tasks.push(id);
        if work.initiative_key.is_some() && work.initiative_key == parent.initiative_key {
            if let Some(predecessor_id) = parent.linked_project_task_id {
                activities.push(botproject::TaskDependency {
                    predecessor_id,
                    dependency_type: botproject::DependencyType::FinishToStart,
                    lag_days: 0,
                    lag_working_ticks: None,
                });
            }
        }
    }
    (tasks, activities)
}

fn apply_task_item(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &GrowthPlanDraft,
    item: &PublishedItem,
    created_ids: &std::collections::BTreeMap<String, Uuid>,
    approver_id: Option<Uuid>,
    selected: &[PublishedItem],
) -> Result<(Uuid, bool), GoalsError> {
    let key = item
        .item_key
        .strip_prefix("task:")
        .unwrap_or(&item.item_key);
    let Some(work) = draft
        .work_items
        .iter()
        .find(|work| work.item_key == key)
    else {
        return Err(GoalsError::NotFound(format!("work_item_not_found:{key}")));
    };
    let clone = work.clone();
    let initiative = clone
        .initiative_key
        .as_ref()
        .and_then(|initiative_key| {
            draft
                .initiatives
                .iter()
                .find(|initiative| &initiative.item_key == initiative_key)
        });
    let project_id = resolve_task_project_id(
        clone.standalone_allowed,
        clone.initiative_key.as_deref(),
        created_ids,
    )?;
    let goal_id = clone.key_result_key.as_ref().and_then(|kr_key| {
        draft.objectives.iter().find_map(|objective| {
            if objective.key_results.iter().any(|kr| &kr.item_key == kr_key) {
                created_ids.get(&format!("goal:{}", objective.item_key)).copied()
            } else {
                None
            }
        })
    });
    if clone.key_result_key.is_some() && goal_id.is_none() {
        return Err(GoalsError::NotFound("goal_not_created".to_string()));
    }
    let assignee_id = clone
        .assignment
        .as_ref()
        .map(|assignment| assignment.user_id);
    // Resolve only selected predecessors from the approved work graph. Tasks
    // supports cross-project links. Project uses its own local activity IDs.
    let (dependencies, project_dependencies) = publication_dependencies(draft, work, selected);
    let reporter_id = approver_id.or(Some(draft.created_by));
    let due_date = clone.due_date.and_then(date_to_utc);
    let description = format!(
        "{}\nExpected output: {}\nAcceptance criteria: {}\nGoals link: {}\nProject activity: {}\nCompletion does not credit revenue; Tasks owns assignment, due date and completion.",
        clone.expected_output,
        clone.expected_output,
        clone.acceptance_criteria.join("; "),
        goal_id
            .map(|id| id.to_string())
            .unwrap_or_else(|| "none".to_string()),
        clone
            .project_activity_key
            .clone()
            .unwrap_or_else(|| "standalone".to_string())
    );
    let sql = "INSERT INTO tasks \
         (id, title, description, status, priority, assignee_id, reporter_id, project_id, due_date, estimated_hours, progress, created_at, updated_at, branch_id, stage, tags, dependencies) \
         VALUES ($1, $2, $3, 'todo', 'medium', $4, $5, $6, $7, $8, 0, NOW(), NOW(), $9, 'plan', '{}'::text[], $10) \
         ON CONFLICT (id) DO NOTHING";
    diesel::sql_query(sql)
        .bind::<SqlUuid, _>(clone.stable_task_id)
        .bind::<Text, _>(&clone.title)
        .bind::<Text, _>(&description)
        .bind::<Nullable<SqlUuid>, _>(&assignee_id)
        .bind::<Nullable<SqlUuid>, _>(&reporter_id)
        .bind::<Nullable<SqlUuid>, _>(&project_id)
        .bind::<Nullable<Timestamptz>, _>(&due_date)
        .bind::<diesel::sql_types::Double, _>(clone.effort_hours)
        .bind::<SqlUuid, _>(context.branch_id)
        .bind::<diesel::sql_types::Array<SqlUuid>, _>(&dependencies)
        .execute(conn)?;
    if let (Some(project_id), Some(project_task_id)) = (project_id, clone.linked_project_task_id) {
        let fallback_end = clone
            .due_date
            .or_else(|| initiative.and_then(|value| value.finish_date))
            .unwrap_or_else(|| Utc::now().date_naive());
        let candidate_start = initiative
            .and_then(|value| value.start_date)
            .unwrap_or(fallback_end);
        let (start_date, end_date) = if candidate_start <= fallback_end {
            (candidate_start, fallback_end)
        } else {
            (fallback_end, candidate_start)
        };
        let duration = u32::try_from((end_date - start_date).num_days().max(0) + 1)
            .unwrap_or(u32::MAX);
        let mut assigned_to = clone.contributor_ids.clone();
        if let Some(assignee) = assignee_id {
            if !assigned_to.contains(&assignee) {
                assigned_to.insert(0, assignee);
            }
        }
        let now = Utc::now();
        let project_task = botproject::ProjectTask {
            id: project_task_id,
            project_id,
            parent_id: None,
            name: clone.title.clone(),
            description: Some(clone.expected_output.clone()),
            task_type: botproject::TaskType::Task,
            start_date,
            end_date,
            duration_days: duration,
            duration_working_minutes: None,
            percent_complete: 0,
            status: botproject::TaskStatus::NotStarted,
            priority: botproject::TaskPriority::Normal,
            assigned_to,
            dependencies: project_dependencies,
            estimated_hours: Some(clone.effort_hours as f32),
            actual_hours: None,
            cost: None,
            notes: Some(description.clone()),
            wbs: format!("1.{}", clone.item_key),
            outline_level: 1,
            is_milestone: false,
            is_summary: false,
            is_critical: false,
            created_at: now,
            updated_at: now,
            actual_start: None,
            actual_finish: None,
            remaining_duration_days: None,
            remaining_work_hours: None,
            physical_percent_complete: None,
            percent_work_complete: None,
            actual_work: Vec::new(),
            fixed_cost: None,
            is_manual: None,
            meta: botproject::TaskMeta::default(),
        };
        botproject::merge_published_items(
            conn,
            context.org_id,
            &[],
            std::slice::from_ref(&project_task),
        )
        .map_err(|error| GoalsError::Database(error.to_string()))?;
    }
    if let Some(project_id) = project_id {
        insert_entity_link(
            conn,
            context.org_id,
            "task",
            &clone.stable_task_id.to_string(),
            &clone.title,
            "project",
            &project_id.to_string(),
            initiative.map(|value| value.title.as_str()).unwrap_or("project"),
            context.user_id,
        )?;
    }
    if let Some(goal_id) = goal_id {
        insert_entity_link(
            conn,
            context.org_id,
            "task",
            &clone.stable_task_id.to_string(),
            &clone.title,
            "goal",
            &goal_id.to_string(),
            clone.key_result_key.as_deref().unwrap_or("goal"),
            context.user_id,
        )?;
    }
    if let (Some(project_id), Some(goal_id)) = (project_id, goal_id) {
        if let Some(initiative) = initiative {
            insert_entity_link(
                conn,
                context.org_id,
                "project",
                &project_id.to_string(),
                &initiative.title,
                "goal",
                &goal_id.to_string(),
                &initiative
                    .key_result_keys
                    .first()
                    .cloned()
                    .unwrap_or_else(|| "goal".to_string()),
                context.user_id,
            )?;
        }
    }
    Ok((clone.stable_task_id, false))
}

// Persist only a safe category. SQL diagnostics and snapshot data stay server-side.
pub(crate) fn publication_failure(app: &str, error: &GoalsError) -> &'static str {
    match error {
        GoalsError::NotFound(reason) if reason.starts_with("project_not_created:") => "project_not_created",
        GoalsError::NotFound(reason) if reason == "goal_not_created" => "goal_not_created",
        GoalsError::NotFound(_) => "proposal_missing",
        GoalsError::Database(reason) if reason.contains("project snapshot parse failed") => "project_snapshot_invalid",
        GoalsError::Database(reason) if reason.contains("project snapshot serialization failed") => "project_snapshot_encoding_failed",
        GoalsError::Database(reason) if reason.starts_with("project storage failed:") => "project_storage_failed",
        _ if app == "tasks" => "task_or_link_failed",
        _ if app == "project" => "project_apply_failed",
        _ => "goal_apply_failed",
    }
}

fn apply_item(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &GrowthPlanDraft,
    item: &mut PublishedItem,
    record: &PublicationRecord,
    approver_id: Option<Uuid>,
) -> Result<(), GrowthPlanError> {
    let created_ids = &record.created_ids;
    if item.status == "created" || item.status == "reused" || item.skipped {
        return Ok(());
    }
    if item.pre_existing {
        item.status = "reused".to_string();
        item.created_id = Some(item.created_id.unwrap_or(item.stable_id));
        return Ok(());
    }
    item.attempts = item.attempts.saturating_add(1);
    let outcome = match item.app.as_str() {
        "goals" => apply_goal_item(conn, context, draft, item, created_ids),
        "project" => apply_project_item(conn, context, draft, item),
        "tasks" => apply_task_item(conn, context, draft, item, created_ids, approver_id, &record.items),
        _ => Err(GoalsError::NotFound("unknown_publication_app".to_string())),
    };
    match outcome {
        Ok((id, reused)) => {
            item.created_id = Some(id);
            item.status = if reused { "reused".to_string() } else { "created".to_string() };
            item.error = None;
            Ok(())
        }
        Err(error) => {
            item.status = "failed".to_string();
            let reason = publication_failure(&item.app, &error);
            item.error = Some(reason.to_string());
            log::warn!(
                "growth plan publication item {} ({}) failed: {error}",
                item.item_key,
                item.app
            );
            // Propagate through Diesel so a late Project/link failure rolls
            // back the task row too. The outer checkpoint records the failure.
            Err(GrowthPlanError::conflict(reason, draft.draft_id))
        }
    }
}

fn advisory_lock_publication(conn: &mut PgConnection, key: &str) -> Result<(), GoalsError> {
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind::<Text, _>(key)
        .execute(conn)
        .map(|_| ())
        .map_err(|error| GoalsError::Database(error.to_string()))
}

pub(crate) fn publication_status(
    items: &[PublishedItem],
    reconciliation: &ContributionReconciliation,
) -> &'static str {
    let incomplete = items
        .iter()
        .any(|entry| !matches!(entry.status.as_str(), "created" | "reused" | "skipped"));
    if incomplete {
        "incomplete"
    } else if reconciliation.has_gap || reconciliation.has_over_allocation
        || items.iter().any(|item| item.skipped || item.status == "skipped")
    {
        "partial"
    } else {
        "complete"
    }
}

fn resumable_action(draft_id: Uuid, revision: u32) -> String {
    format!(
        "POST /api/goals/growth-plan/{draft_id}/publish with resume=true and expected_revision={revision}"
    )
}

pub fn publish_plan(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &mut GrowthPlanDraft,
    request: &PublishRequest,
    actor_role: &str,
) -> Result<PublishResponse, GrowthPlanError> {
    if request.expected_revision != draft.revision {
        return Err(GrowthPlanError::conflict(
            "stale_revision",
            draft.draft_id,
        ));
    }
    if draft.status == "cancelled" || draft.status == "rejected" {
        return Err(GrowthPlanError::conflict(
            "plan_not_publishable",
            draft.draft_id,
        ));
    }
    if is_observer_role(actor_role) {
        return Err(GrowthPlanError::forbidden("observer_cannot_publish"));
    }
    if request.subset_keys.as_ref().is_some_and(Vec::is_empty) {
        return Err(GrowthPlanError::validation("empty_subset", "subset_keys"));
    }
    if let Some(keys) = &request.subset_keys {
        if keys.iter().any(|key| !draft.initiatives.iter().any(|item| &item.item_key == key))
            || draft.initiatives.iter().any(|item| item.pinned && !keys.contains(&item.item_key))
        {
            return Err(GrowthPlanError::validation("invalid_subset", "subset_keys"));
        }
    }
    let subset_keys = request.subset_keys.clone();
    let idempotency_key =
        publication_idempotency_key(draft.draft_id, draft.revision, subset_keys.as_deref());
    let latest = store::load_latest_publication(
        conn, context.org_id, context.branch_id, draft.draft_id,
    )?;
    let existing = latest.filter(|record| {
        record.idempotency_key == idempotency_key
            || (request.resume.unwrap_or(false)
                && record.revision == draft.revision
                && subset_keys.is_none()
                && matches!(record.status.as_str(), "incomplete" | "in_progress" | "complete" | "partial")
                && !record.cancelled)
    });
    if let Some(record) = existing.as_ref() {
        if matches!(record.status.as_str(), "complete" | "partial")
            && !record.cancelled
        {
            return Ok(PublishResponse {
                publication: record.clone(),
                draft_id: draft.draft_id,
                revision: draft.revision,
                created_ids: record.created_ids.clone(),
                incomplete: record.incomplete,
                resumable_action: record.resumable_action.clone(),
                duplicate_notifications: 0,
                live_records_before_consent: 0,
            });
        }
    }
    // Repeating the same idempotent publication request auto-resumes an
    // incomplete record, preserving attempts and already-created ids. Consent
    // is required only when starting new authorized work.
    let resume_record = existing.as_ref().filter(|record| {
        (record.status == "incomplete" || record.status == "in_progress")
            && !record.cancelled
    });
    let is_resume = resume_record.is_some();
    if request.resume.unwrap_or(false) && !is_resume {
        return Err(GrowthPlanError::conflict("publication_not_found", draft.draft_id));
    }
    if !is_resume && request.consent != Some(true) {
        return Err(GrowthPlanError::forbidden("publish_consent_required"));
    }
    super::baseline_source::require_current(conn, draft)?;
    if !is_resume {
        // Apply subset/rejection and recompute gaps BEFORE approval validation.
        // If this changes the approved plan graph, refuse and require a
        // recomputed revision + fresh approval instead of committing it under
        // a stale approval.
        let before_hash = draft_plan_hash(draft);
        let before_diff = review::diff_hash(&draft.review.diff);
        let mut scope_changed = false;
        if let Some(subset) = subset_keys.as_deref() {
            if !apply_subset_selection(draft, subset).is_empty() {
                scope_changed = true;
            }
        }
        if let Some(key) = request
            .reject_branch_key
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            if !reject_branch(draft, key, None).is_empty() {
                scope_changed = true;
            }
        }
        if scope_changed {
            refresh_review_after_scope_change(draft, actor_role);
            if draft_plan_hash(draft) != before_hash
                || review::diff_hash(&draft.review.diff) != before_diff
            {
                return Err(GrowthPlanError::conflict(
                    "plan_changed_during_publish",
                    draft.draft_id,
                ));
            }
        }
    }
    if let Err(error) = validate_approval_for_publish(conn, draft, request, actor_role) {
        if draft
            .approval
            .as_ref()
            .map(|approval| !approval.valid)
            .unwrap_or(false)
        {
            store::save_draft(conn, context, draft).map_err(GrowthPlanError::from)?;
        }
        return Err(error);
    }
    let approver_id = draft.approval.as_ref().map(|approval| approval.approver_id);
    if request.approver_id.is_some() && request.approver_id != approver_id {
        return Err(GrowthPlanError::conflict("approver_changed", draft.draft_id));
    }
    if let Some(existing) = resume_record {
        if request.reject_branch_key.is_some() || existing.approver_id != approver_id {
            return Err(GrowthPlanError::conflict("publication_scope_changed", draft.draft_id));
        }
        let record = existing.clone();
        return finish_publication(conn, context, draft, record);
    }
    let approval_hash = draft
        .approval
        .as_ref()
        .map(|approval| approval.plan_hash.clone())
        .unwrap_or_else(|| draft_plan_hash(draft));
    let consent = review::consent_record(
        draft.draft_id,
        draft.revision,
        context.user_id,
        actor_role,
        "publish",
        request.notification_preview.as_deref(),
        true,
        Some(&approval_hash),
    );
    draft.consent_history.push(consent.clone());
    let recipient_names: std::collections::BTreeMap<Uuid, String> = draft
        .org_units
        .iter()
        .filter_map(|unit| {
            unit.lead_user_id
                .map(|id| (id, unit.lead_name.clone().unwrap_or_else(|| id.to_string())))
        })
        .collect();
    draft.notifications = build_notifications(
        draft.draft_id,
        draft.revision,
        &request.notification_recipients,
        &recipient_names,
        request.notification_preview.as_deref(),
        request.notification_send_consent.unwrap_or(false),
        request.outreach_consent.unwrap_or(false),
    );
    let record = PublicationRecord {
        publication_id: stable_item_id(draft.draft_id, &idempotency_key),
        draft_id: draft.draft_id,
        revision: draft.revision,
        status: "in_progress".to_string(),
        idempotency_key: idempotency_key.clone(),
        approver_id,
        started_at: Some(Utc::now()),
        completed_at: None,
        items: prepare_publication_items(draft, subset_keys.as_deref()),
        created_ids: Default::default(),
        incomplete: true,
        resumable_action: Some(resumable_action(draft.draft_id, draft.revision)),
        notifications_sent: 0,
        subset_keys: subset_keys.clone(),
        consent_kind: Some("publish".to_string()),
        cancelled: false,
    };
    // Persist the initial publication intent before touching live apps so a
    // crash after this line resumes instead of creating a second copy.
    {
        use diesel::Connection;
        conn.transaction::<(), GrowthPlanError, _>(|conn| {
            advisory_lock_publication(conn, &draft.draft_id.to_string())?;
            check_stored_approval(conn, context, draft)?;
            // Another publisher may have acquired the lock after our first read.
            if store::load_latest_publication(conn, context.org_id, context.branch_id, draft.draft_id)?
                .is_some_and(|prior| prior.revision == draft.revision)
            {
                return Err(GrowthPlanError::conflict("publication_already_started", draft.draft_id));
            }
            store::save_consent(conn, context, draft.draft_id, &consent)?;
            draft.publication = record.clone();
            store::save_draft(conn, context, draft)?;
            store::save_publication(conn, context, &record).map_err(GrowthPlanError::from)?;
            Ok(())
        })?;
    }
    finish_publication(conn, context, draft, record)
}

// Serialise only one checkpoint at a time. A concurrent retry must reload
// instead of replacing newer successful IDs with an older failure record.
fn check_stored_approval(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &GrowthPlanDraft,
) -> Result<(), GrowthPlanError> {
    let stored = store::load_draft(conn, context.org_id, context.branch_id, draft.draft_id)?
        .ok_or_else(|| GrowthPlanError::not_found(draft.draft_id))?;
    let same_approval = stored.approval.as_ref().zip(draft.approval.as_ref())
        .is_some_and(|(current, expected)| {
            current.valid && current.bound_revision == draft.revision
                && current.plan_hash == expected.plan_hash && current.diff_hash == expected.diff_hash
                && current.approver_id == expected.approver_id && current.approved_at == expected.approved_at
        });
    if stored.revision != draft.revision || !same_approval || stored.publication.cancelled
        || matches!(stored.status.as_str(), "cancelled" | "rejected")
    {
        return Err(GrowthPlanError::conflict("approval_changed", draft.draft_id));
    }
    Ok(())
}

fn lock_checkpoint(
    conn: &mut PgConnection,
    context: ActivityContext,
    record: &PublicationRecord,
    draft: &GrowthPlanDraft,
) -> Result<(), GrowthPlanError> {
    advisory_lock_publication(conn, &record.draft_id.to_string())?;
    check_stored_approval(conn, context, draft)?;
    let latest = store::load_latest_publication(
        conn, context.org_id, context.branch_id, record.draft_id,
    )?.ok_or_else(|| GrowthPlanError::conflict("publication_not_found", record.draft_id))?;
    if latest.publication_id != record.publication_id
        || latest.cancelled || latest.status != record.status
        || latest.items.len() != record.items.len()
        || latest.items.iter().zip(&record.items).any(|(a, b)| {
            a.item_key != b.item_key || a.attempts != b.attempts
                || a.status != b.status || a.created_id != b.created_id
        })
    {
        return Err(GrowthPlanError::conflict("publication_advanced", record.draft_id));
    }
    Ok(())
}

fn finish_publication(
    conn: &mut PgConnection,
    context: ActivityContext,
    draft: &mut GrowthPlanDraft,
    mut record: PublicationRecord,
) -> Result<PublishResponse, GrowthPlanError> {
    use diesel::Connection;
    let approver_id = record.approver_id;
    for index in 0..record.items.len() {
        let mut item = record.items[index].clone();
        if item.status == "created" || item.status == "reused" || item.skipped {
            if let Some(id) = item.created_id {
                record.created_ids.entry(item.item_key.clone()).or_insert(id);
            }
            continue;
        }
        conn.transaction::<(), GrowthPlanError, _>(|conn| {
            lock_checkpoint(conn, context, &record, draft)?;
            if item.attempts >= MAX_PUBLICATION_ATTEMPTS {
                item.status = "failed".to_string();
                item.error = Some("max_attempts_exhausted".to_string());
            } else {
                // Savepoint isolates a late link/snapshot failure. Commit the
                // resulting ID or failure and its checkpoint together.
                item.error = None;
                let result = conn.transaction::<(), GrowthPlanError, _>(|conn| {
                    apply_item(conn, context, draft, &mut item, &record, approver_id)
                });
                if let Err(error) = result {
                    item.status = "failed".to_string();
                    item.created_id = None;
                    item.error.get_or_insert_with(|| error.code.to_string());
                    // Waiting for a parent is not a child write attempt.
                    if matches!(item.error.as_deref(), Some("project_not_created" | "goal_not_created")) {
                        item.attempts = item.attempts.saturating_sub(1);
                    }
                } else if let Some(id) = item.created_id {
                    record.created_ids.insert(item.item_key.clone(), id);
                }
            }
            record.items[index] = item;
            record.status = "in_progress".to_string();
            record.incomplete = true;
            store::save_publication(conn, context, &record)?;
            Ok(())
        })?;
    }
    conn.transaction::<(), GrowthPlanError, _>(|conn| {
        lock_checkpoint(conn, context, &record, draft)?;
        record.status = publication_status(&record.items, &draft.contribution_reconciliation).to_string();
        if record.status == "complete"
            && (record.subset_keys.is_some() || draft.initiatives.iter().any(|item| !item.included))
        {
            record.status = "partial".to_string();
        }
        record.incomplete = record.status == "incomplete";
        record.completed_at = (!record.incomplete).then(Utc::now);
        record.resumable_action = record.incomplete.then(|| resumable_action(draft.draft_id, draft.revision));
        record.notifications_sent = 0;
        draft.publication = record.clone();
        draft.status = match record.status.as_str() {
            "complete" => "published".to_string(),
            "partial" => "partially_published".to_string(),
            _ => "publication_incomplete".to_string(),
        };
        draft.updated_at = Utc::now();
        store::save_publication(conn, context, &record)?;
        store::save_draft(conn, context, draft)?;
        Ok(())
    })?;
    Ok(PublishResponse {
        publication: record.clone(),
        draft_id: draft.draft_id,
        revision: draft.revision,
        created_ids: record.created_ids,
        incomplete: record.incomplete,
        resumable_action: record.resumable_action,
        duplicate_notifications: 0,
        live_records_before_consent: 0,
    })
}
