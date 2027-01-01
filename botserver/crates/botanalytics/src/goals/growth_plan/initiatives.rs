//! Turns department key results into linked initiatives with charters, a WBS
//! preview, dates and explicit reuse/extension decisions (#4299).

use super::cascade::stable_item_id;
use super::types::*;
use chrono::{Datelike, Duration, NaiveDate};
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

fn name_has(name: &str, words: &[&str]) -> bool {
    let lowered = name.to_lowercase();
    words.iter().any(|word| lowered.contains(word))
}

fn add_workdays(start: NaiveDate, working_days: i64) -> NaiveDate {
    let mut cursor = start;
    let mut remaining = working_days.max(0);
    while remaining > 0 {
        cursor += Duration::days(1);
        if cursor.weekday().number_from_monday() <= 5 {
            remaining -= 1;
        }
    }
    cursor
}

fn is_active_project(project: &ExistingProjectRef) -> bool {
    let status = project.status.trim().to_lowercase();
    !matches!(
        status.as_str(),
        "completed" | "complete" | "done" | "cancelled" | "canceled" | "archived" | "closed"
    )
}

fn project_overlaps_period(project: &ExistingProjectRef, start: NaiveDate, end: NaiveDate) -> bool {
    let starts_after_period = project.start_date.is_some_and(|date| date > end);
    let ends_before_period = project.end_date.is_some_and(|date| date < start);
    !(starts_after_period || ends_before_period)
}

fn project_matches(project: &ExistingProjectRef, unit: &OrgUnitSnapshot) -> bool {
    if project.unit_ids.contains(&unit.id) {
        return true;
    }
    let haystack = format!(
        "{} {} {}",
        project.name,
        project.description.clone().unwrap_or_default(),
        project.tags.join(" ")
    )
    .to_lowercase();
    let unit_name = unit.name.to_lowercase();
    if !unit_name.is_empty() && haystack.contains(&unit_name) {
        return true;
    }
    let keywords: Vec<&str> = if name_has(&unit.name, &["customer success", "sucesso", "expansion", "expans"]) {
        vec!["renewal", "renew", "retention", "renov", "customer success", "sucesso", "expansion"]
    } else if name_has(&unit.name, &["marketing", "sales", "vendas", "comercial"]) {
        vec!["pipeline", "qualified", "campaign", "campanha", "lead", "sales", "vendas", "comercial"]
    } else if name_has(&unit.name, &["pricing", "precifica", "preço", "precos"]) {
        vec!["pricing", "precifica", "price", "preço"]
    } else if name_has(&unit.name, &["finance", "financ", "controladoria"]) {
        vec!["reconciliation", "reconcili", "finance", "financ", "close", "fechamento"]
    } else {
        vec![]
    };
    keywords.iter().any(|keyword| haystack.contains(keyword))
}

fn project_is_accessible(
    project: &ExistingProjectRef,
    authorized_units: &HashSet<Uuid>,
    denied_units: &HashSet<Uuid>,
) -> bool {
    !project.unit_ids.is_empty()
        && project.unit_ids.iter().all(|id| {
            !denied_units.contains(id) && authorized_units.contains(id)
        })
}

fn match_existing_project<'a>(
    context: &'a InitiativeContext,
    units: &[&OrgUnitSnapshot],
    proposed_title: &str,
    start: NaiveDate,
    end: NaiveDate,
    claimed_projects: &HashSet<Uuid>,
) -> Option<&'a ExistingProjectRef> {
    let authorized_units: HashSet<Uuid> = context
        .units
        .iter()
        .filter(|unit| unit.included && !unit.restricted)
        .map(|unit| unit.id)
        .collect();
    let denied_units: HashSet<Uuid> = context
        .units
        .iter()
        .filter(|unit| unit.restricted || !unit.included)
        .map(|unit| unit.id)
        .collect();
    let title = proposed_title.to_lowercase();
    context.existing_projects.iter().find(|project| {
        if !is_active_project(project)
            || claimed_projects.contains(&project.id)
            || !project_is_accessible(project, &authorized_units, &denied_units)
            || !project_overlaps_period(project, start, end)
        {
            return false;
        }
        if units.iter().any(|unit| project_matches(project, unit)) {
            return true;
        }
        let name = project.name.to_lowercase();
        !name.is_empty() && (name == title || title.contains(&name) || name.contains(&title))
    })
}

fn date_range(project: &ExistingProjectRef) -> String {
    format!(
        "{}..{}",
        project
            .start_date
            .map(|date| date.to_string())
            .unwrap_or_else(|| "?".to_string()),
        project
            .end_date
            .map(|date| date.to_string())
            .unwrap_or_else(|| "?".to_string())
    )
}

fn match_explanation(project: &ExistingProjectRef, reason: &str) -> String {
    format!(
        "matched active project {} ({}) by id/scope/dates {}; {}",
        project.id,
        project.name,
        date_range(project),
        reason
    )
}

fn project_deep_link(
    project_id: Option<Uuid>,
    draft_id: Uuid,
    revision: u32,
    standalone_task: bool,
) -> Option<String> {
    if standalone_task {
        return None;
    }
    match project_id {
        Some(project_id) => Some(format!("app://project?project_id={project_id}")),
        None => Some(format!(
            "app://project?growth_plan_id={draft_id}&revision={revision}&preview=wbs"
        )),
    }
}

fn goals_return_link(draft_id: Uuid, revision: u32) -> String {
    format!("app://goals?tab=growth-plan&plan_id={draft_id}&revision={revision}")
}

#[derive(Debug, Clone, Default)]
pub struct InitiativeContext {
    pub draft_id: Uuid,
    pub revision: u32,
    pub units: Vec<OrgUnitSnapshot>,
    pub objectives: Vec<ProposedObjective>,
    pub contributions: Vec<ContributionComponent>,
    pub existing_projects: Vec<ExistingProjectRef>,
    pub period_start: Option<NaiveDate>,
    pub period_end: Option<NaiveDate>,
    pub currency: String,
    pub rerun_unit_id: Option<Uuid>,
    pub pinned_item_keys: Vec<String>,
    pub excluded_item_keys: Vec<String>,
    pub previous: Vec<InitiativeProposal>,
    pub available_hours_by_unit: BTreeMap<Uuid, f64>,
}

fn key_result_keys_for_unit(objectives: &[ProposedObjective], unit_id: Uuid) -> Vec<String> {
    objectives
        .iter()
        .filter(|objective| objective.unit_id == Some(unit_id))
        .flat_map(|objective| {
            objective
                .key_results
                .iter()
                .map(|key_result| key_result.item_key.clone())
        })
        .collect()
}

fn contribution_for_unit<'a>(
    contributions: &'a [ContributionComponent],
    unit_id: Uuid,
) -> Option<&'a ContributionComponent> {
    contributions.iter().find(|component| {
        component.unit_id == unit_id || component.contributor_unit_ids.contains(&unit_id)
    })
}

fn contribution_for_units<'a>(
    contributions: &'a [ContributionComponent],
    units: &[&OrgUnitSnapshot],
) -> Option<&'a ContributionComponent> {
    units
        .iter()
        .filter_map(|unit| contribution_for_unit(contributions, unit.id))
        .find(|component| component.amount.is_some() && component.kind.counts_toward_revenue())
        .or_else(|| {
            units
                .iter()
                .find_map(|unit| contribution_for_unit(contributions, unit.id))
        })
}

fn impact_range(
    contribution: Option<&ContributionComponent>,
    currency: &str,
) -> (Option<String>, Option<String>) {
    match contribution {
        Some(component) => match component.amount.as_deref() {
            Some(amount) if component.kind.counts_toward_revenue() => (
                Some(format!("{amount} {currency}")),
                Some(format!("up to {amount} {currency} if leading indicators convert")),
            ),
            Some(amount) => (
                Some(format!("supporting indicator: {amount} {currency}; not recognized as revenue")),
                Some(format!("up to {amount} {currency} as a leading indicator only")),
            ),
            None => match component.kind {
                ContributionKind::MeasurementOwner => (
                    Some("measurement owner: reconciliation and returns controls; no revenue attributed".to_string()),
                    Some("no revenue recognized; controls reduce leakage risk".to_string()),
                ),
                ContributionKind::SupportingIndicator => (
                    Some("supporting indicator only; not recognized as revenue".to_string()),
                    Some("leading indicator only; no revenue recognized on completion".to_string()),
                ),
                _ => (
                    Some("expected impact not yet quantified".to_string()),
                    Some("confirm range before approval".to_string()),
                ),
            },
        },
        None => (
            Some("expected impact not yet quantified".to_string()),
            Some("confirm range before approval".to_string()),
        ),
    }
}

fn build_rows(
    key_prefix: &str,
    deliverables: &[(String, String, Option<NaiveDate>, f64)],
    start: NaiveDate,
) -> (Vec<Deliverable>, Vec<InitiativeMilestone>, Vec<GanttRow>) {
    let mut deliverables_out = Vec::new();
    let mut milestones = Vec::new();
    let mut rows = Vec::new();
    let mut cursor = start;
    for (index, (name, output, desired_due, effort)) in deliverables.iter().enumerate() {
        let item_key = format!("{key_prefix}:deliverable:{}", index + 1);
        let row_start = cursor;
        let due = desired_due.unwrap_or_else(|| add_workdays(row_start, 5 + index as i64 * 3));
        let finish = due.max(row_start);
        cursor = finish;
        deliverables_out.push(Deliverable {
            item_key: item_key.clone(),
            name: name.clone(),
            expected_output: output.clone(),
            acceptance_criteria: vec![
                "Output reviewed by the accountable owner".to_string(),
                "Evidence linked to the key result; no revenue recognized on completion".to_string(),
            ],
            owner_id: None,
            due_date: Some(finish),
            milestone: index == deliverables.len().saturating_sub(1),
        });
        milestones.push(InitiativeMilestone {
            item_key: format!("{key_prefix}:milestone:{}", index + 1),
            name: format!("{name} delivered"),
            due_date: Some(finish),
            kind: if index == deliverables.len().saturating_sub(1) {
                "delivery_milestone".to_string()
            } else {
                "leading_indicator".to_string()
            },
            realized_revenue: false,
        });
        rows.push(GanttRow {
            item_key: item_key.clone(),
            name: name.clone(),
            start_date: Some(row_start),
            finish_date: Some(finish),
            effort_hours: *effort,
            owner_id: None,
            dependency_keys: if index == 0 {
                Vec::new()
            } else {
                vec![format!("{key_prefix}:deliverable:{index}")]
            },
            milestone: false,
        });
    }
    (deliverables_out, milestones, rows)
}

fn preserve_policy(
    mut proposal: InitiativeProposal,
    context: &InitiativeContext,
    previous: Option<&InitiativeProposal>,
) -> InitiativeProposal {
    let key = proposal.item_key.clone();
    let was_pinned = previous.map(|item| item.pinned).unwrap_or(false);
    proposal.pinned = was_pinned || context.pinned_item_keys.iter().any(|item| item == &key);
    let explicitly_excluded = context.excluded_item_keys.iter().any(|item| item == &key);
    if explicitly_excluded {
        proposal.included = false;
        proposal.excluded_reason = Some("excluded_by_manager".to_string());
    } else {
        if proposal.excluded_reason.is_none() {
            if let Some(previous) = previous {
                if !previous.included {
                    proposal.included = false;
                    proposal.excluded_reason = previous
                        .excluded_reason
                        .clone()
                        .or_else(|| Some("excluded_by_manager".to_string()));
                }
            }
        }
        if proposal.pinned
            && proposal.excluded_reason.as_deref() == Some("not_in_published_subset")
        {
            proposal.included = true;
            proposal.excluded_reason = None;
        }
    }
    proposal
}

/// Builds initiative proposals from the authorized department KRs. Marketing
/// and Sales share one pipeline initiative; Customer Success reuses or extends
/// an active renewal project; Pricing gets a review; Finance gets a lightweight
/// reconciliation task.
pub fn propose_initiatives(context: &InitiativeContext) -> Result<Vec<InitiativeProposal>, GrowthPlanError> {
    if context.units.len() > MAX_CASCADE_UNITS {
        return Err(GrowthPlanError::validation(
            "cascade_unit_bound_exceeded",
            "org_units",
        ));
    }
    let currency = context.currency.clone();
    let start = context
        .period_start
        .unwrap_or_else(|| NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or_default());
    let end = context
        .period_end
        .unwrap_or_else(|| start + Duration::days(364));
    let excluded: HashSet<String> = context.excluded_item_keys.iter().cloned().collect();
    let pinned: HashSet<String> = context.pinned_item_keys.iter().cloned().collect();
    let included_units: Vec<&OrgUnitSnapshot> = context
        .units
        .iter()
        .filter(|unit| unit.included && !unit.restricted && unit.kind == "department")
        .collect();
    let mut proposals: Vec<InitiativeProposal> = Vec::new();
    let mut handled_units: HashSet<Uuid> = HashSet::new();

    let marketing = included_units
        .iter()
        .find(|unit| name_has(&unit.name, &["marketing", "growth"]))
        .copied();
    let sales = included_units
        .iter()
        .find(|unit| name_has(&unit.name, &["sales", "vendas", "comercial"]))
        .copied();
    let shared_units: Vec<&OrgUnitSnapshot> = [marketing, sales].into_iter().flatten().collect();
    let mut claimed_projects: HashSet<Uuid> = HashSet::new();
    if let Some(rerun_unit) = context.rerun_unit_id {
        for previous in &context.previous {
            let in_rerun = if previous.item_key == "initiative:qualified-pipeline" {
                shared_units.iter().any(|unit| unit.id == rerun_unit)
            } else {
                previous.item_key == format!("initiative:{rerun_unit}")
            };
            if !in_rerun {
                if let Some(project_id) = previous.existing_project_id {
                    claimed_projects.insert(project_id);
                }
            }
        }
    }
    if !shared_units.is_empty() {
        let shared_key = "initiative:qualified-pipeline".to_string();
        let previous = context
            .previous
            .iter()
            .find(|item| item.item_key == shared_key);
        let rerun_touches_shared = context
            .rerun_unit_id
            .is_some_and(|department| shared_units.iter().any(|unit| unit.id == department));
        let preserve = context.rerun_unit_id.is_some()
            && !rerun_touches_shared
            && previous.is_some();
        if preserve {
            if let Some(previous) = previous {
                if let Some(project_id) = previous.existing_project_id {
                    claimed_projects.insert(project_id);
                }
                proposals.push(preserve_policy(previous.clone(), context, Some(previous)));
            }
        } else {
            let team_ids: Vec<Uuid> = shared_units.iter().map(|unit| unit.id).collect();
            let key_result_keys: Vec<String> = shared_units
                .iter()
                .flat_map(|unit| key_result_keys_for_unit(&context.objectives, unit.id))
                .collect();
            let sponsor = shared_units
                .iter()
                .find_map(|unit| unit.lead_user_id)
                .or_else(|| context.units.iter().find_map(|unit| unit.lead_user_id));
            let deliverables_spec: Vec<(String, String, Option<NaiveDate>, f64)> = vec![
                (
                    "Qualified pipeline campaign".to_string(),
                    "Shared Marketing/Sales campaign brief and launch checklist".to_string(),
                    None,
                    40.0,
                ),
                (
                    "Qualified lead handoff and conversion review".to_string(),
                    "Weekly qualified pipeline review with conversion evidence".to_string(),
                    None,
                    24.0,
                ),
            ];
            let total_effort: f64 = deliverables_spec.iter().map(|item| item.3).sum();
            let (deliverables, milestones, wbs) = build_rows(
                &shared_key,
                &deliverables_spec,
                start,
            );
            let planned_finish = wbs
                .iter()
                .filter_map(|row| row.finish_date)
                .max()
                .unwrap_or(start);
            let existing = match_existing_project(
                context,
                &shared_units,
                "Qualified pipeline programme",
                start,
                end,
                &claimed_projects,
            );
            if let Some(project) = existing {
                claimed_projects.insert(project.id);
            }
            let contribution = contribution_for_units(&context.contributions, &shared_units);
            let (impact_low, impact_high) = match contribution.and_then(|item| item.amount.clone()) {
                Some(amount) => (
                    Some(format!("pipeline leading indicator for {amount} {currency}")),
                    Some(format!(
                        "up to {amount} {currency} if qualified pipeline converts to revenue"
                    )),
                ),
                None => impact_range(contribution, &currency),
            };
            let mut available_total = 0.0;
            let mut any_available = false;
            for team_id in &team_ids {
                if let Some(hours) = context.available_hours_by_unit.get(team_id) {
                    available_total += *hours;
                    any_available = true;
                }
            }
            let capacity_short = any_available && available_total + 0.001 < total_effort;
            let reason = if existing.is_some() {
                "existing active project covers the shared pipeline scope; propose reuse instead of duplicate projects"
            } else {
                "no active project covers both units; propose new shared initiative"
            };
            let mut proposal = InitiativeProposal {
                item_key: shared_key.clone(),
                initiative_id: stable_item_id(context.draft_id, &shared_key),
                title: "Qualified pipeline programme".to_string(),
                why_needed: "Marketing and Sales share one qualified-pipeline initiative instead of two duplicating projects".to_string(),
                kind: existing.map(|_| "reuse_existing").unwrap_or("new_project").to_string(),
                existing_project_id: existing.map(|project| project.id),
                existing_project_dates: existing.map(|project| ExistingProjectDateSnapshot {
                    start_date: project.start_date,
                    end_date: project.end_date,
                }),
                match_explanation: existing
                    .map(|project| match_explanation(project, reason))
                    .unwrap_or_else(|| reason.to_string()),
                key_result_keys,
                accountable_sponsor_id: sponsor,
                sponsor_missing: sponsor.is_none(),
                expected_impact_low: impact_low,
                expected_impact_high: impact_high,
                assumptions: vec![
                    "Pipeline is a leading indicator and never recognized as revenue".to_string(),
                    "One project is shared by Marketing and Sales with clear contributors".to_string(),
                    "Dates use Monday-Friday working days; confirm holidays and capacity before approval".to_string(),
                ],
                scope: "Joint qualified-pipeline campaign, handoff and conversion review".to_string(),
                deliverables,
                dependencies: Vec::new(),
                milestones,
                budget: Some("0.00".to_string()),
                team_ids,
                start_date: Some(start),
                finish_date: Some(planned_finish),
                financial_attribution_key: contribution.map(|component| component.item_key.clone()),
                attribution_once: true,
                included: !excluded.contains(&shared_key),
                pinned: pinned.contains(&shared_key),
                excluded_reason: if excluded.contains(&shared_key) {
                    Some("excluded_by_manager".to_string())
                } else {
                    None
                },
                infeasible_reason: if planned_finish > end {
                    Some("target_period_too_short_for_campaign".to_string())
                } else if capacity_short {
                    Some("cannot_deliver_with_available_resources".to_string())
                } else {
                    None
                },
                wbs,
                return_deep_link: goals_return_link(context.draft_id, context.revision),
                project_deep_link: project_deep_link(
                    existing.map(|project| project.id),
                    context.draft_id,
                    context.revision,
                    false,
                ),
            };
            proposal = preserve_policy(proposal, context, previous);
            proposals.push(proposal);
        }
        for unit in &shared_units {
            handled_units.insert(unit.id);
        }
        if proposals.len() > MAX_PLAN_INITIATIVES {
            return Err(GrowthPlanError::validation(
                "initiative_bound_exceeded",
                "initiatives",
            ));
        }
    }

    for unit in included_units
        .iter()
        .copied()
        .filter(|unit| !handled_units.contains(&unit.id))
    {
        let key = format!("initiative:{}", unit.id);
        let previous = context.previous.iter().find(|item| item.item_key == key);
        if context.rerun_unit_id.is_some_and(|department| department != unit.id) {
            if let Some(previous) = previous {
                if let Some(project_id) = previous.existing_project_id {
                    claimed_projects.insert(project_id);
                }
                proposals.push(preserve_policy(previous.clone(), context, Some(previous)));
                continue;
            }
        }
        let kind_hint = if name_has(&unit.name, &["customer success", "sucesso", "expansion", "expans"]) {
            "expansion"
        } else if name_has(&unit.name, &["pricing", "precifica", "preço", "precos"]) {
            "pricing"
        } else if name_has(&unit.name, &["finance", "financ", "controladoria"]) {
            "finance"
        } else if name_has(&unit.name, &["operations", "opera", "ops"]) {
            "operations"
        } else {
            "generic"
        };
        let title = match kind_hint {
            "expansion" => format!("{} expansion and renewals", unit.name),
            "pricing" => "Pricing review".to_string(),
            "finance" => "Revenue reconciliation and returns control".to_string(),
            "operations" => format!("{} delivery capacity plan", unit.name),
            _ => format!("{} growth initiative", unit.name),
        };
        let existing = if kind_hint == "finance" {
            None
        } else {
            match_existing_project(
                context,
                &[unit],
                &title,
                start,
                end,
                &claimed_projects,
            )
        };
        if let Some(project) = existing {
            claimed_projects.insert(project.id);
        }
        let kind = if kind_hint == "finance" {
            "simple_task"
        } else if let Some(project) = existing {
            if kind_hint == "expansion"
                && is_active_project(project)
                && project
                    .end_date
                    .map(|project_end| project_end > start)
                    .unwrap_or(true)
            {
                "extend_existing"
            } else {
                "reuse_existing"
            }
        } else {
            "new_project"
        };
        let deliverables_spec: Vec<(String, String, Option<NaiveDate>, f64)> = match kind_hint {
            "expansion" => vec![
                ("Renewal playbook and account list".to_string(), "Prioritized renewal/expansion list with owners".to_string(), None, 32.0),
                ("Expansion offer and success check-ins".to_string(), "Approved expansion offers and tracked check-ins".to_string(), None, 24.0),
            ],
            "pricing" => vec![
                ("Retained-volume price analysis".to_string(), "Price effect analysis excluding expansion and churn".to_string(), None, 32.0),
                ("Pricing committee approval".to_string(), "Approved price schedule and communication plan".to_string(), None, 8.0),
            ],
            "finance" => vec![
                ("Monthly revenue reconciliation".to_string(), "Signed revenue reconciliation with refunds, reversals and duplicates explained".to_string(), None, 8.0),
            ],
            "operations" => vec![
                ("Capacity model and bottleneck review".to_string(), "Capacity model covering delivery lead time and hiring constraints".to_string(), None, 24.0),
            ],
            _ => vec![
                (format!("{} growth plan", unit.name), "Approved department plan and milestones".to_string(), None, 24.0),
            ],
        };
        let (deliverables, milestones, wbs) = build_rows(&key, &deliverables_spec, start);
        let planned_finish = wbs
            .iter()
            .filter_map(|row| row.finish_date)
            .max()
            .unwrap_or(start);
        let sponsor = unit.lead_user_id.or_else(|| {
            context
                .units
                .iter()
                .find(|company| company.kind == "company")
                .and_then(|company| company.lead_user_id)
        });
        let contribution = contribution_for_unit(&context.contributions, unit.id);
        let (impact_low, impact_high) = impact_range(contribution, &currency);
        let effort: f64 = deliverables_spec.iter().map(|item| item.3).sum();
        let available = context.available_hours_by_unit.get(&unit.id).copied();
        let capacity_short = available.is_some_and(|hours| hours + 0.001 < effort);
        let infeasible = planned_finish > end || capacity_short;
        let shared_exists = proposals
            .iter()
            .any(|proposal| proposal.item_key == "initiative:qualified-pipeline");
        let reason = if existing.is_some() {
            if kind == "extend_existing" {
                "active renewal project covers part of the scope, propose extension"
            } else {
                "scope already covered, propose reuse"
            }
        } else if kind_hint == "finance" {
            "lightweight Finance reconciliation needs no project; propose standalone task"
        } else {
            "no active project matches scope and dates; propose new project"
        };
        let match_text = existing
            .map(|project| match_explanation(project, reason))
            .unwrap_or_else(|| reason.to_string());
        let mut proposal = InitiativeProposal {
            item_key: key.clone(),
            initiative_id: stable_item_id(context.draft_id, &key),
            title: title.clone(),
            why_needed: format!("supports the {} key results and contribution to the approved growth delta", unit.name),
            kind: kind.to_string(),
            existing_project_id: existing.map(|project| project.id),
            existing_project_dates: existing.map(|project| ExistingProjectDateSnapshot {
                start_date: project.start_date,
                end_date: project.end_date,
            }),
            match_explanation: match_text,
            key_result_keys: key_result_keys_for_unit(&context.objectives, unit.id),
            accountable_sponsor_id: sponsor,
            sponsor_missing: sponsor.is_none(),
            expected_impact_low: impact_low,
            expected_impact_high: impact_high,
            assumptions: vec![
                "Department contribution is attributed once even when several teams collaborate".to_string(),
                "Delivery milestones are not realized revenue".to_string(),
                "Dates use Monday-Friday working days; confirm holidays and capacity before approval".to_string(),
            ],
            scope: format!("{} scope for {}", title, unit.name),
            deliverables,
            dependencies: if kind_hint == "pricing" && shared_exists {
                vec!["initiative:qualified-pipeline".to_string()]
            } else {
                Vec::new()
            },
            milestones,
            budget: Some("0.00".to_string()),
            team_ids: vec![unit.id],
            start_date: Some(start),
            finish_date: Some(planned_finish),
            financial_attribution_key: contribution.map(|item| item.item_key.clone()),
            attribution_once: true,
            included: !excluded.contains(&key),
            pinned: pinned.contains(&key),
            excluded_reason: if excluded.contains(&key) {
                Some("excluded_by_manager".to_string())
            } else {
                None
            },
            infeasible_reason: if infeasible {
                Some("cannot_deliver_in_target_period_with_available_resources".to_string())
            } else {
                None
            },
            wbs,
            return_deep_link: goals_return_link(context.draft_id, context.revision),
            project_deep_link: project_deep_link(
                existing.map(|project| project.id),
                context.draft_id,
                context.revision,
                kind == "simple_task",
            ),
        };
        proposal = preserve_policy(proposal, context, previous);
        proposals.push(proposal);
        if proposals.len() > MAX_PLAN_INITIATIVES {
            return Err(GrowthPlanError::validation(
                "initiative_bound_exceeded",
                "initiatives",
            ));
        }
    }
    Ok(proposals)
}

/// Decomposes selected initiatives into deliverables and actionable work items.
/// A stand-alone action (for example Finance reconciliation) needs no project.
pub fn decompose_work_items(
    context: &InitiativeContext,
    initiatives: &[InitiativeProposal],
) -> Vec<WorkItemProposal> {
    let start = context.period_start.unwrap_or_else(|| {
        NaiveDate::from_ymd_opt(2026, 1, 1).unwrap_or_default()
    });
    let mut items = Vec::new();
    for initiative in initiatives
        .iter()
        .filter(|initiative| initiative.included && initiative.excluded_reason.is_none())
    {
        for (deliverable_index, deliverable) in initiative.deliverables.iter().enumerate() {
            if items.len() >= MAX_WORK_ITEMS {
                break;
            }
            let key = format!("{}:{}", initiative.item_key, deliverable.item_key);
            let task_id = stable_item_id(context.draft_id, &key);
            let owner = deliverable.owner_id.or(initiative.accountable_sponsor_id);
            let team_count = initiative.team_ids.len();
            let team_index = if team_count == 0 {
                0
            } else {
                deliverable_index % team_count
            };
            let unit_id = initiative.team_ids.get(team_index).copied();
            let key_result_key = if team_count > 1 && !initiative.key_result_keys.is_empty() {
                Some(initiative.key_result_keys[team_index % initiative.key_result_keys.len()].clone())
            } else {
                initiative.key_result_keys.first().cloned()
            };
            let linked_goal_id = key_result_key.as_ref().and_then(|key| {
                context
                    .objectives
                    .iter()
                    .find(|objective| {
                        objective
                            .key_results
                            .iter()
                            .any(|key_result| &key_result.item_key == key)
                    })
                    .map(|objective| objective.id)
            });
            let due = deliverable
                .due_date
                .or_else(|| Some(add_workdays(start, 10)));
            items.push(WorkItemProposal {
                item_key: key.clone(),
                stable_task_id: task_id,
                title: deliverable.name.clone(),
                accountable_owner_id: owner,
                contributor_ids: Vec::new(),
                expected_output: deliverable.expected_output.clone(),
                acceptance_criteria: deliverable.acceptance_criteria.clone(),
                required_skills: match initiative.kind.as_str() {
                    "pricing" => vec!["pricing".to_string(), "finance".to_string()],
                    "simple_task" => vec!["finance".to_string(), "reconciliation".to_string()],
                    "extend_existing" | "reuse_existing" => vec!["customer success".to_string()],
                    _ => vec!["pipeline".to_string(), "sales".to_string()],
                },
                effort_hours: initiative
                    .wbs
                    .iter()
                    .find(|row| row.name == deliverable.name)
                    .map(|row| row.effort_hours)
                    .unwrap_or(8.0),
                due_date: due,
                predecessor_keys: Vec::new(),
                predecessor_task_ids: Vec::new(),
                unit_id,
                key_result_key,
                initiative_key: Some(initiative.item_key.clone()),
                project_activity_key: if initiative.kind == "simple_task" {
                    None
                } else {
                    Some(format!("project:{}:activity:{}", initiative.initiative_id, deliverable.item_key))
                },
                standalone_allowed: initiative.kind == "simple_task",
                assignment: None,
                unassigned_reason: None,
                linked_task_id: None,
                linked_project_task_id: if initiative.kind == "simple_task" {
                    None
                } else {
                    Some(stable_item_id(
                        context.draft_id,
                        &format!("project-task:{key}"),
                    ))
                },
                linked_goal_id,
                completion_credits_revenue: false,
                owner_of_assignment: "Tasks".to_string(),
                owner_of_due_date: "Tasks".to_string(),
                owner_of_completion: "Tasks".to_string(),
                make_task_consent: false,
                autotask_consent: false,
                outreach_consent: false,
            });
        }
    }
    // Wire predecessor ids by stable key so shared dependencies stay stable.
    let ids: HashMap<String, Uuid> = items
        .iter()
        .map(|item| (item.item_key.clone(), item.stable_task_id))
        .collect();
    let last_by_initiative: HashMap<String, String> = items
        .iter()
        .filter_map(|item| {
            item.initiative_key
                .clone()
                .map(|key| (key, item.item_key.clone()))
        })
        .collect();
    let initiative_dependencies: HashMap<String, Vec<String>> = initiatives
        .iter()
        .map(|initiative| (initiative.item_key.clone(), initiative.dependencies.clone()))
        .collect();
    for index in 1..items.len() {
        if items[index].initiative_key.is_some()
            && items[index].initiative_key == items[index - 1].initiative_key
        {
            let predecessor_key = items[index - 1].item_key.clone();
            if let Some(predecessor_id) = ids.get(&predecessor_key).copied() {
                items[index].predecessor_keys.push(predecessor_key);
                items[index].predecessor_task_ids.push(predecessor_id);
            }
        }
    }
    for item in items.iter_mut() {
        let Some(initiative_key) = item.initiative_key.clone() else {
            continue;
        };
        let Some(dependencies) = initiative_dependencies.get(&initiative_key) else {
            continue;
        };
        for dependency in dependencies {
            let Some(predecessor_key) = last_by_initiative.get(dependency).cloned() else {
                continue;
            };
            if item.predecessor_keys.contains(&predecessor_key) {
                continue;
            }
            item.predecessor_keys.push(predecessor_key.clone());
            if let Some(predecessor_id) = ids.get(&predecessor_key).copied() {
                item.predecessor_task_ids.push(predecessor_id);
            }
        }
    }
    items
}

#[cfg(test)]
mod project_scope_tests {
    use super::project_is_accessible;
    use crate::goals::growth_plan::types::ExistingProjectRef;
    use std::collections::HashSet;
    use uuid::Uuid;

    #[test]
    fn reuse_requires_every_text_scoped_unit_to_be_authorized() {
        let sales = Uuid::from_u128(1);
        let marketing = Uuid::from_u128(2);
        let restricted = Uuid::from_u128(3);
        let project = |unit_ids| ExistingProjectRef {
            unit_ids, ..ExistingProjectRef::default()
        };
        let allowed = HashSet::from([sales, marketing]);
        let denied = HashSet::from([restricted]);
        assert!(project_is_accessible(&project(vec![sales, marketing]), &allowed, &denied));
        assert!(!project_is_accessible(&project(vec![sales, restricted]), &allowed, &denied));
        assert!(!project_is_accessible(&project(vec![sales, Uuid::from_u128(4)]), &allowed, &denied));
        assert!(!project_is_accessible(&project(Vec::new()), &allowed, &denied));
    }
}

/// Keeps only initiatives in the selected subset or marked pinned.
pub fn retain_selected_initiatives(
    initiatives: &mut [InitiativeProposal],
    subset_keys: &[String],
) -> Vec<String> {
    let wanted: HashSet<&str> = subset_keys.iter().map(String::as_str).collect();
    let mut excluded = Vec::new();
    for initiative in initiatives.iter_mut() {
        if wanted.contains(initiative.item_key.as_str()) || initiative.pinned {
            initiative.included = true;
            initiative.excluded_reason = None;
        } else {
            initiative.included = false;
            initiative.excluded_reason = Some("not_in_published_subset".to_string());
            excluded.push(initiative.item_key.clone());
        }
    }
    excluded
}
