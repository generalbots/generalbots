//! Review, approval binding, consent history and one-page preview (#4297).

use super::cascade::stable_item_id;
use super::types::*;
use chrono::Utc;
use std::collections::BTreeMap;
use uuid::Uuid;

fn fnv1a_hex(value: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in value.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

pub fn plan_hash<T: serde::Serialize>(value: &T) -> String {
    match serde_json::to_string(value) {
        Ok(json) => fnv1a_hex(&json),
        Err(_) => fnv1a_hex("unserializable"),
    }
}

pub fn diff_hash(rows: &[ReviewDiffRow]) -> String {
    plan_hash(&rows)
}

pub fn is_observer_role(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "read_only_observer" | "observer" | "viewer" | "guest" | "restricted_viewer"
    )
}

pub fn can_edit_plan(role: &str) -> bool {
    let role = role.trim().to_ascii_lowercase();
    matches!(
        role.as_str(),
        "vp"
            | "admin"
            | "executive"
            | "department_head"
            | "manager"
            | "lead"
            | "restricted_manager"
            | ""
    )
}

pub fn can_approve_plan(role: &str, unit_scope: Option<Uuid>, approver_unit: Option<Uuid>) -> bool {
    let role = role.trim().to_ascii_lowercase();
    if is_observer_role(&role) {
        return false;
    }
    match role.as_str() {
        "vp" | "admin" | "executive" | "" => true,
        "department_head" | "manager" | "lead" | "restricted_manager" => {
            match (unit_scope, approver_unit) {
                (Some(scope), Some(own)) => scope == own,
                (None, _) | (_, None) => false,
            }
        }
        _ => false,
    }
}

/// Computes the stable hash of the mutable plan graph (the same payload that
/// `build_review` hashes) so approval validation can detect any change even if
/// a caller mutated a draft without rebuilding the cached review.
pub fn draft_plan_hash(draft: &GrowthPlanDraft) -> String {
    let payload = serde_json::json!({
        "draft_id": draft.draft_id,
        "revision": draft.revision,
        "revenue": draft.revenue,
        "contributions": draft.contributions,
        "initiatives": draft.initiatives,
        "work_items": draft.work_items,
    });
    plan_hash(&payload)
}

fn redact_money(value: &mut MoneyValue) {
    value.amount = "restricted".to_string();
    value.minor_units = 0;
}

fn redact_gap(gap: &mut ContributionGap) {
    if gap.amount.is_some() {
        gap.amount = Some("restricted".to_string());
    }
}

fn redact_reconciliation(reconciliation: &mut ContributionReconciliation) {
    for field in [
        &mut reconciliation.target_delta,
        &mut reconciliation.approved_delta,
        &mut reconciliation.allocated_incremental,
        &mut reconciliation.uncovered,
        &mut reconciliation.over_allocated,
        &mut reconciliation.supporting_total,
    ] {
        *field = "restricted".to_string();
    }
    for gap in reconciliation
        .duplicate_coverage
        .iter_mut()
        .chain(reconciliation.gaps.iter_mut())
        .chain(reconciliation.over_allocations.iter_mut())
    {
        redact_gap(gap);
    }
}

fn redact_revenue(revenue: &mut RevenueResolution) {
    revenue.calculation = "financial_detail_restricted".to_string();
    revenue.baseline_provenance = None;
    revenue.annual_forecast = None;
    revenue.equivalent_prior_year_window = None;
    for value in [
        revenue.baseline.as_mut(),
        revenue.absolute_target.as_mut(),
        revenue.incremental_delta.as_mut(),
    ]
    .into_iter()
    .flatten()
    {
        redact_money(value);
    }
}

pub fn build_diff(
    objectives: &[ProposedObjective],
    initiatives: &[InitiativeProposal],
    work_items: &[WorkItemProposal],
    revenue_changed: bool,
) -> Vec<ReviewDiffRow> {
    let mut rows = Vec::new();
    for objective in objectives {
        let action = match objective.state.as_str() {
            "reuse" if revenue_changed => "changed",
            "reuse" => "unchanged",
            _ => "created",
        };
        rows.push(ReviewDiffRow {
            app: "goals".to_string(),
            item_key: objective.item_key.clone(),
            action: action.to_string(),
            title: objective.title.clone(),
            detail: objective.rationale.clone(),
            linked_id: objective.reused_objective_id.or(Some(objective.id)),
            drill_down: format!(
                "goals:{}:{}",
                objective.level,
                objective.unit_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "company".to_string())
            ),
            included: true,
        });
        for key_result in &objective.key_results {
            let kr_action = if objective.state == "reuse" && !revenue_changed {
                "unchanged"
            } else if objective.state == "reuse" && revenue_changed {
                "changed"
            } else {
                "created"
            };
            rows.push(ReviewDiffRow {
                app: "goals".to_string(),
                item_key: key_result.item_key.clone(),
                action: kr_action.to_string(),
                title: key_result.title.clone(),
                detail: key_result.rationale.clone(),
                linked_id: None,
                drill_down: format!("goals:key_result:{}", key_result.item_key),
                included: true,
            });
        }
    }
    for initiative in initiatives {
        let action = if !initiative.included || initiative.excluded_reason.is_some() {
            "excluded"
        } else {
            match initiative.kind.as_str() {
                "reuse_existing" => "unchanged",
                "extend_existing" => "changed",
                "simple_task" => "created",
                _ => "created",
            }
        };
        rows.push(ReviewDiffRow {
            app: if initiative.kind == "simple_task" {
                "tasks".to_string()
            } else {
                "project".to_string()
            },
            item_key: initiative.item_key.clone(),
            action: action.to_string(),
            title: initiative.title.clone(),
            detail: format!("{} — {}", initiative.kind, initiative.match_explanation),
            linked_id: initiative.existing_project_id.or(Some(initiative.initiative_id)),
            drill_down: initiative
                .project_deep_link
                .clone()
                .unwrap_or_else(|| initiative.return_deep_link.clone()),
            included: initiative.included && initiative.excluded_reason.is_none(),
        });
    }
    for item in work_items {
        let excluded = item
            .initiative_key
            .as_ref()
            .map(|key| {
                !initiatives.iter().any(|initiative| {
                    &initiative.item_key == key
                        && initiative.included
                        && initiative.excluded_reason.is_none()
                })
            })
            .unwrap_or(false);
        let action = if excluded {
            "excluded"
        } else if item.linked_task_id.is_some() {
            "unchanged"
        } else {
            "created"
        };
        rows.push(ReviewDiffRow {
            app: "tasks".to_string(),
            item_key: item.item_key.clone(),
            action: action.to_string(),
            title: item.title.clone(),
            detail: format!(
                "{}h due {} owner {}; completion never credits revenue",
                item.effort_hours,
                item.due_date
                    .map(|date| date.to_string())
                    .unwrap_or_else(|| "unset".to_string()),
                item.accountable_owner_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "unassigned".to_string())
            ),
            linked_id: item.linked_task_id.or(Some(item.stable_task_id)),
            drill_down: format!("tasks:{}", item.item_key),
            included: !excluded,
        });
    }
    rows.truncate(MAX_REVIEW_DIFF);
    rows
}

pub fn group_diff_by_app(rows: &[ReviewDiffRow]) -> BTreeMap<String, Vec<ReviewDiffRow>> {
    let mut grouped: BTreeMap<String, Vec<ReviewDiffRow>> = BTreeMap::new();
    for row in rows {
        grouped
            .entry(row.app.clone())
            .or_default()
            .push(row.clone());
    }
    grouped
}

pub fn build_notifications(
    draft_id: Uuid,
    revision: u32,
    approver_id: Option<Uuid>,
    recipients: &[Uuid],
    recipient_names: &BTreeMap<Uuid, String>,
    content_preview: Option<&str>,
    send_authorized: bool,
    outreach_authorized: bool,
) -> Vec<NotificationPreview> {
    let mut seen = Vec::new();
    for recipient in recipients {
        if seen.contains(recipient) {
            continue;
        }
        seen.push(*recipient);
    }
    let names: Vec<String> = seen
        .iter()
        .map(|id| {
            recipient_names
                .get(id)
                .cloned()
                .unwrap_or_else(|| id.to_string())
        })
        .collect();
    let preview = content_preview
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            format!(
                "Growth plan revision {} published. Review your department tasks in Tasks.; plan_id={}",
                revision, draft_id
            )
        });
    vec![NotificationPreview {
        item_key: format!("notification:{draft_id}:{revision}"),
        recipient_ids: seen,
        recipient_names: names,
        content_preview: preview,
        separate_consent_required: true,
        send_authorized,
        outreach_authorized,
        sent: false,
    }]
}

pub fn consent_record(
    draft_id: Uuid,
    revision: u32,
    actor_id: Uuid,
    actor_role: &str,
    kind: &str,
    note: Option<&str>,
    implies_consent: bool,
    payload: Option<&str>,
) -> ConsentRecord {
    let key = format!(
        "consent:{draft_id}:{revision}:{kind}:{actor_id}:{:?}",
        note.unwrap_or_default()
    );
    ConsentRecord {
        id: stable_item_id(draft_id, &key),
        kind: kind.to_string(),
        actor_id,
        actor_role: actor_role.to_string(),
        revision,
        at: Utc::now(),
        note: note.map(str::to_string),
        implies_consent,
        payload_hash: payload.map(fnv1a_hex),
    }
}

pub fn bind_approval_scoped(
    draft_id: Uuid,
    revision: u32,
    approver_id: Uuid,
    approver_role: &str,
    note: Option<&str>,
    approved_revision: u32,
    hash: &str,
    diff: &[ReviewDiffRow],
    unit_scope: Option<Uuid>,
    approver_unit: Option<Uuid>,
    financial_source_revision: Option<String>,
) -> Result<PlanApproval, GrowthPlanError> {
    if approved_revision != revision {
        return Err(GrowthPlanError::conflict(
            "approval_revision_mismatch",
            draft_id,
        ));
    }
    if !can_approve_plan(approver_role, unit_scope, approver_unit) {
        return Err(GrowthPlanError::forbidden("approver_cannot_publish"));
    }
    Ok(PlanApproval {
        bound_revision: revision,
        approver_id,
        approver_role: approver_role.trim().to_ascii_lowercase(),
        approved_at: Utc::now(),
        plan_hash: hash.to_string(),
        diff_hash: diff_hash(diff),
        financial_source_revision,
        valid: true,
        invalidated_reason: None,
        visible_diff: diff.to_vec(),
        responsible_approver_id: Some(approver_id),
        note: note.map(str::to_string),
    })
}

pub fn bind_approval(
    draft_id: Uuid,
    revision: u32,
    approver_id: Uuid,
    approver_role: &str,
    note: Option<&str>,
    approved_revision: u32,
    hash: &str,
    diff: &[ReviewDiffRow],
) -> Result<PlanApproval, GrowthPlanError> {
    // Unscoped callers cannot prove unit membership; scoped managers must use
    // `bind_approval_scoped`.
    bind_approval_scoped(
        draft_id,
        revision,
        approver_id,
        approver_role,
        note,
        approved_revision,
        hash,
        diff,
        None,
        None,
        None,
    )
}

/// Revalidates roles, unit membership, financial source revision, project
/// dates and availability before committing. Any changed input invalidates the
/// approval and leaves the difference visible.
pub fn revalidate_approval(
    approval: &mut PlanApproval,
    current_revision: u32,
    current_plan_hash: &str,
    current_source_revision: Option<&str>,
    approved_source_revision: Option<&str>,
    roles_ok: bool,
    membership_ok: bool,
    project_dates_ok: bool,
    availability_ok: bool,
) -> bool {
    if approval.bound_revision != current_revision {
        approval.valid = false;
        approval.invalidated_reason = Some(format!(
            "plan_revision_changed:{}->{}",
            approval.bound_revision, current_revision
        ));
        return false;
    }
    if approval.plan_hash != current_plan_hash {
        approval.valid = false;
        approval.invalidated_reason = Some("plan_diff_changed".to_string());
        return false;
    }
    if current_source_revision != approved_source_revision {
        approval.valid = false;
        approval.invalidated_reason = Some(format!(
            "financial_source_revision_changed:{}->{}",
            approved_source_revision.unwrap_or("unset"),
            current_source_revision.unwrap_or("unset")
        ));
        return false;
    }
    for (ok, reason) in [
        (roles_ok, "role_or_permission_changed"),
        (membership_ok, "unit_membership_changed"),
        (project_dates_ok, "project_dates_changed"),
        (availability_ok, "availability_changed"),
    ] {
        if !ok {
            approval.valid = false;
            approval.invalidated_reason = Some(reason.to_string());
            return false;
        }
    }
    approval.valid = true;
    approval.invalidated_reason = None;
    true
}

pub struct ReviewSources<'a> {
    pub draft_id: Uuid,
    pub revision: u32,
    pub revenue: &'a RevenueResolution,
    pub org_units: &'a [OrgUnitSnapshot],
    pub objectives: &'a [ProposedObjective],
    pub contributions: &'a [ContributionComponent],
    pub reconciliation: &'a ContributionReconciliation,
    pub initiatives: &'a [InitiativeProposal],
    pub work_items: &'a [WorkItemProposal],
    pub assignment: &'a AssignmentPreview,
    pub notifications: &'a [NotificationPreview],
    pub approval: Option<&'a PlanApproval>,
    pub consent_history: &'a [ConsentRecord],
    pub actor_role: &'a str,
    pub revenue_changed: bool,
    pub restricted_finance: bool,
}

pub fn build_review(sources: ReviewSources<'_>) -> PlanReview {
    let diff = build_diff(
        sources.objectives,
        sources.initiatives,
        sources.work_items,
        sources.revenue_changed,
    );
    let diff_by_app = group_diff_by_app(&diff);
    let owners: Vec<OrgOwnerRow> = sources
        .org_units
        .iter()
        .filter(|unit| unit.included && unit.kind != "company")
        .map(|unit| OrgOwnerRow {
            unit_id: Some(unit.id),
            unit_name: unit.name.clone(),
            owner_id: unit.lead_user_id,
            owner_name: unit.lead_name.clone(),
            missing_accountability: unit.lead_user_id.is_none(),
            reason: if unit.lead_user_id.is_none() {
                Some("manager_missing".to_string())
            } else {
                None
            },
        })
        .collect();
    let reused_work: Vec<ReviewDiffRow> = diff
        .iter()
        .filter(|row| row.action == "unchanged" && row.app != "goals")
        .cloned()
        .collect();
    let mut deadlines = Vec::new();
    for item in sources.work_items {
        deadlines.push(DeadlineRow {
            item_key: item.item_key.clone(),
            title: item.title.clone(),
            due_date: item.due_date,
            owner_id: item.accountable_owner_id,
            unit_id: item.unit_id,
            app: "tasks".to_string(),
        });
    }
    for initiative in sources.initiatives {
        for deliverable in &initiative.deliverables {
            deadlines.push(DeadlineRow {
                item_key: deliverable.item_key.clone(),
                title: deliverable.name.clone(),
                due_date: deliverable.due_date,
                owner_id: initiative.accountable_sponsor_id,
                unit_id: initiative.team_ids.first().copied(),
                app: "project".to_string(),
            });
        }
    }
    let estimated_costs: Vec<CostEstimate> = sources
        .initiatives
        .iter()
        .filter(|initiative| initiative.included)
        .map(|initiative| {
            let effort: f64 = initiative.wbs.iter().map(|row| row.effort_hours).sum();
            CostEstimate {
                item_key: format!("{}:estimated_cost", initiative.item_key),
                label: format!("{} delivery effort", initiative.title),
                amount: format!("{:.2}", effort * 100.0),
                currency: sources.revenue.currency.clone(),
                assumption: "illustrative internal rate 100/currency per hour; confirm before starting"
                    .to_string(),
            }
        })
        .collect();
    let plan_payload = serde_json::json!({
        "draft_id": sources.draft_id,
        "revision": sources.revision,
        "revenue": sources.revenue,
        "contributions": sources.contributions,
        "initiatives": sources.initiatives,
        "work_items": sources.work_items,
    });
    let hash = plan_hash(&plan_payload);
    let mut revenue = sources.revenue.clone();
    let mut reconciliation = sources.reconciliation.clone();
    let mut estimated_costs = estimated_costs;
    let mut planned_projects = sources.initiatives.to_vec();
    let mut financial_calculation = sources.revenue.calculation.clone();
    if sources.restricted_finance {
        redact_revenue(&mut revenue);
        redact_reconciliation(&mut reconciliation);
        financial_calculation = "financial_detail_restricted".to_string();
        for cost in estimated_costs.iter_mut() {
            cost.amount = "restricted".to_string();
        }
        for initiative in planned_projects.iter_mut() {
            if initiative.budget.is_some() {
                initiative.budget = Some("restricted".to_string());
            }
            if initiative.expected_impact_low.is_some() {
                initiative.expected_impact_low = Some("restricted".to_string());
            }
            if initiative.expected_impact_high.is_some() {
                initiative.expected_impact_high = Some("restricted".to_string());
            }
        }
    }
    let approver_id = sources
        .approval
        .and_then(|approval| approval.responsible_approver_id);
    let approver_role = sources.approval.map(|approval| approval.approver_role.clone());
    PlanReview {
        draft_id: sources.draft_id,
        revision: sources.revision,
        plan_hash: hash,
        financial_calculation,
        revenue,
        contribution_reconciliation: reconciliation,
        department_tree: sources.org_units.to_vec(),
        owners,
        planned_projects,
        reused_work,
        tasks: sources.work_items.to_vec(),
        deadlines,
        unfilled_capacity: sources.assignment.unassigned.clone(),
        estimated_costs,
        diff: diff.clone(),
        diff_by_app,
        notifications: sources.notifications.to_vec(),
        approval: sources.approval.cloned(),
        consent_history: sources.consent_history.to_vec(),
        approver_id,
        approver_role,
        can_edit: can_edit_plan(sources.actor_role),
        restricted_finance: sources.restricted_finance,
    }
}
