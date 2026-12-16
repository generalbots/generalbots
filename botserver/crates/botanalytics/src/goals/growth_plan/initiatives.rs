//! Turns department key results into linked initiatives with charters, a WBS
//! preview, dates and explicit reuse/extension decisions (#4299).

use super::cascade::stable_item_id;
use super::types::*;
use chrono::{Datelike, Duration, NaiveDate};

fn name_has(name: &str, words: &[&str]) -> bool {
    let lowered = name.to_ascii_lowercase();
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

fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").ok()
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
    .to_ascii_lowercase();
    let unit_name = unit.name.to_ascii_lowercase();
    if !unit_name.is_empty() && haystack.contains(&unit_name) {
        return true;
    }
    let keywords: Vec<&str> = if name_has(&unit.name, &["customer success", "sucesso", "expansion", "expans"]) {
        vec!["renewal", "renew", "retention", "renov", "customer success", "sucesso", "expansion"]
    } else if name_has(&unit.name, &["marketing", "sales", "vendas"]) {
        vec!["pipeline", "qualified", "campaign", "campanha", "lead", "sales", "vendas"]
    } else if name_has(&unit.name, &["pricing", "precifica", "preço", "precos"]) {
        vec!["pricing", "precifica", "price", "preço"]
    } else if name_has(&unit.name, &["finance", "financ", "controladoria"]) {
        vec!["reconciliation", "reconcili", "finance", "financ", "close", "fechamento"]
    } else {
        vec![]
    };
    keywords.iter().any(|keyword| haystack.contains(keyword))
}

fn match_existing_project<'a>(
    projects: &'a [ExistingProjectRef],
    unit: &OrgUnitSnapshot,
    proposed_title: &str,
) -> Option<&'a ExistingProjectRef> {
    let title = proposed_title.to_ascii_lowercase();
    projects.iter().find(|project| {
        if project_matches(project, unit) {
            return true;
        }
        let name = project.name.to_ascii_lowercase();
        !name.is_empty() && (name == title || title.contains(&name) || name.contains(&title))
    })
}

fn project_deep_link(project_id: Uuid) -> String {
    format!("app://project?project_id={project_id}")
}

fn goals_return_link(draft_id: Uuid, revision: u32) -> String {
    format!(
        "app://goals?tab=growth-plan&plan_id={draft_id}&revision={revision}"
    )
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
    pub target_period: String,
    pub currency: String,
    pub rerun_unit_id: Option<Uuid>,
    pub pinned_item_keys: Vec<String>,
    pub excluded_item_keys: Vec<String>,
    pub previous: Vec<InitiativeProposal>,
    pub available_hours_by_unit: std::collections::BTreeMap<Uuid, f64>,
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
    contributions
        .iter()
        .find(|component| {
            component.unit_id == unit_id || component.contributor_unit_ids.contains(&unit_id)
        })
}

fn build_rows(
    draft_id: Uuid,
    key_prefix: &str,
    deliverables: &[(String, String, Option<NaiveDate>, f64)],
    start: NaiveDate,
    currency: &str,
) -> (Vec<Deliverable>, Vec<InitiativeMilestone>, Vec<GanttRow>) {
    let mut deliverables_out = Vec::new();
    let mut milestones = Vec::new();
    let mut rows = Vec::new();
    let mut touched_date = start;
    let _ = currency;
    for (index, (name, output, desired_due, effort)) in deliverables.iter().enumerate() {
        let item_key = format!("{key_prefix}:deliverable:{}", index + 1);
        let due = desired_due.unwrap_or_else(|| add_workdays(touched_date, 5 + index as i64 * 3));
        let finish = due.max(start);
        if finish > touched_date {
            touched_date = finish;
        }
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
            start_date: Some(start),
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
    let excluded: std::collections::HashSet<String> =
        context.excluded_item_keys.iter().cloned().collect();
    let pinned: std::collections::HashSet<String> =
        context.pinned_item_keys.iter().cloned().collect();
    let included_units: Vec<&OrgUnitSnapshot> = context
        .units
        .iter()
        .filter(|unit| unit.included && unit.kind == "department")
        .collect();
    let mut proposals: Vec<InitiativeProposal> = Vec::new();
    let mut handled_units: std::collections::HashSet<Uuid> = std::collections::HashSet::new();

    let marketing = included_units
        .iter()
        .find(|unit| name_has(&unit.name, &["marketing", "growth"]))
        .copied();
    let sales = included_units
        .iter()
        .find(|unit| name_has(&unit.name, &["sales", "vendas", "comercial"]))
        .copied();
    let shared_units: Vec<&OrgUnitSnapshot> = [marketing, sales]
        .into_iter()
        .flatten()
        .collect();
    if !shared_units.is_empty() {
        let shared_key = "initiative:qualified-pipeline".to_string();
        let previous = context
            .previous
            .iter()
            .find(|item| item.item_key == shared_key);
        let preserve = context
            .rerun_unit_id
            .map(|department| shared_units.iter().all(|unit| unit.id != department))
            .unwrap_or(false)
            && previous.is_some();
        if preserve {
            if let Some(previous) = previous {
                proposals.push(previous.clone());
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
            let (deliverables, milestones, wbs) = build_rows(
                context.draft_id,
                &shared_key,
                &[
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
                ],
                start,
                &currency,
            );
            let existing = match_existing_project(
                &context.existing_projects,
                shared_units.first().copied().unwrap_or(&empty_snapshot()),
                "Qualified pipeline programme",
            );
            let contribution = sales
                .and_then(|unit| contribution_for_unit(&context.contributions, unit.id));
            proposals.push(InitiativeProposal {
                item_key: shared_key.clone(),
                initiative_id: stable_item_id(context.draft_id, &shared_key),
                title: "Qualified pipeline programme".to_string(),
                why_needed: "Marketing and Sales share one qualified-pipeline initiative instead of two duplicating projects".to_string(),
                kind: existing.map(|_| "reuse_existing").unwrap_or("new_project").to_string(),
                existing_project_id: existing.map(|project| project.id),
                match_explanation: existing
                    .map(|project| {
                        format!(
                            "matched active project {} by id/scope/dates {}..{}",
                            project.id,
                            project
                                .start_date
                                .map(|date| date.to_string())
                                .unwrap_or_else(|| "?".to_string()),
                            project
                                .end_date
                                .map(|date| date.to_string())
                                .unwrap_or_else(|| "?".to_string())
                        )
                    })
                    .unwrap_or_else(|| "no existing project covers both units; propose new shared initiative".to_string()),
                key_result_keys,
                accountable_sponsor_id: sponsor,
                sponsor_missing: sponsor.is_none(),
                expected_impact_low: contribution
                    .and_then(|component| component.amount.clone())
                    .map(|amount| format!("pipeline leading indicator for {amount} {currency}")),
                expected_impact_high: None,
                assumptions: vec![
                    "Pipeline is a leading indicator and never recognized as revenue".to_string(),
                    "One project is shared by Marketing and Sales with clear contributors".to_string(),
                ],
                scope: "Joint qualified-pipeline campaign, handoff and conversion review".to_string(),
                deliverables,
                dependencies: Vec::new(),
                milestones,
                budget: Some("0.00".to_string()),
                team_ids,
                start_date: Some(start),
                finish_date: Some(add_workdays(start, 20).min(end)),
                financial_attribution_key: contribution.map(|component| component.item_key.clone()),
                attribution_once: true,
                included: !excluded.contains(&shared_key),
                pinned: pinned.contains(&shared_key),
                excluded_reason: if excluded.contains(&shared_key) {
                    Some("excluded_by_manager".to_string())
                } else {
                    None
                },
                infeasible_reason: if end < start + Duration::days(20) {
                    Some("target_period_too_short_for_campaign".to_string())
                } else {
                    None
                },
                wbs,
                return_deep_link: goals_return_link(context.draft_id, context.revision),
                project_deep_link: existing.map(|project| project_deep_link(project.id)),
            });
        }
        for unit in &shared_units {
            handled_units.insert(unit.id);
        }
    }

    for unit in included_units
        .iter()
        .copied()
        .filter(|unit| !handled_units.contains(&unit.id))
    {
        let key = format!("initiative:{}", unit.id);
        if context.rerun_unit_id.is_some_and(|department| department != unit.id) {
            if let Some(previous) = context.previous.iter().find(|item| item.item_key == key) {
                proposals.push(previous.clone());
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
        let existing = match_existing_project(&context.existing_projects, unit, &title);
        let kind = if kind_hint == "finance" {
            "simple_task"
        } else if let Some(project) = existing {
            if kind_hint == "expansion"
                && project.status.eq_ignore_ascii_case("active")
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
        let (deliverables, milestones, wbs) = build_rows(
            context.draft_id,
            &key,
            &deliverables_spec,
            start,
            &currency,
        );
        let sponsor = unit.lead_user_id.or_else(|| {
            context
                .units
                .iter()
                .find(|company| company.kind == "company")
                .and_then(|company| company.lead_user_id)
        });
        let contribution = contribution_for_unit(&context.contributions, unit.id);
        let effort: f64 = deliverables_spec.iter().map(|item| item.3).sum();
        let available = context.available_hours_by_unit.get(&unit.id).copied();
        let infeasible = end < add_workdays(start, 15)
            || available
                .map(|hours| hours + 0.001 < effort)
                .unwrap_or(false);
        proposals.push(InitiativeProposal {
            item_key: key.clone(),
            initiative_id: stable_item_id(context.draft_id, &key),
            title: title.clone(),
            why_needed: format!("supports the {} key results and contribution to the approved growth delta", unit.name),
            kind: kind.to_string(),
            existing_project_id: existing.map(|project| project.id),
            match_explanation: existing
                .map(|project| {
                    format!(
                        "matched existing project {} by id/scope/dates; {}",
                        project.id,
                        if kind == "extend_existing" {
                            "active renewal project covers part of the scope, propose extension"
                        } else {
                            "scope already covered, propose reuse"
                        }
                    )
                })
                .unwrap_or_else(|| "no active project matches scope and dates; propose new project".to_string()),
            key_result_keys: key_result_keys_for_unit(&context.objectives, unit.id),
            accountable_sponsor_id: sponsor,
            sponsor_missing: sponsor.is_none(),
            expected_impact_low: contribution
                .and_then(|item| item.amount.clone())
                .map(|amount| format!("{amount} {currency}")),
            expected_impact_high: contribution
                .and_then(|item| item.amount.clone())
                .map(|amount| format!("up to {amount} {currency} if leading indicators convert")),
            assumptions: vec![
                "Department contribution is attributed once even when several teams collaborate".to_string(),
                "Delivery milestones are not realized revenue".to_string(),
            ],
            scope: format!("{} scope for {}", title, unit.name),
            deliverables,
            dependencies: if kind_hint == "pricing" {
                vec!["initiative:qualified-pipeline".to_string()]
            } else {
                Vec::new()
            },
            milestones,
            budget: contribution
                .and_then(|item| item.amount.clone())
                .map(|_| "0.00".to_string()),
            team_ids: vec![unit.id],
            start_date: Some(start),
            finish_date: Some(add_workdays(start, 15).min(end)),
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
            project_deep_link: existing.map(|project| project_deep_link(project.id)),
        });
        if proposals.len() > MAX_PLAN_INITIATIVES {
            return Err(GrowthPlanError::validation(
                "initiative_bound_exceeded",
                "initiatives",
            ));
        }
    }
    Ok(proposals)
}

fn empty_snapshot() -> OrgUnitSnapshot {
    OrgUnitSnapshot {
        id: Uuid::nil(),
        name: String::new(),
        ..OrgUnitSnapshot::default()
    }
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
        for deliverable in &initiative.deliverables {
            if items.len() >= MAX_WORK_ITEMS {
                break;
            }
            let key = format!("{}:{}", initiative.item_key, deliverable.item_key);
            let task_id = stable_item_id(context.draft_id, &key);
            let owner = initiative.accountable_sponsor_id;
            let unit_id = initiative.team_ids.first().copied();
            let key_result_key = initiative.key_result_keys.first().cloned();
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
                linked_goal_id: None,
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
    let ids: std::collections::HashMap<String, Uuid> = items
        .iter()
        .map(|item| (item.item_key.clone(), item.stable_task_id))
        .collect();
    for index in 1..items.len() {
        if items[index].initiative_key == items[index - 1].initiative_key {
            let predecessor_key = items[index - 1].item_key.clone();
            let predecessor_id = ids.get(&predecessor_key).copied();
            items[index].predecessor_keys = vec![predecessor_key];
            items[index].predecessor_task_ids = predecessor_id.into_iter().collect();
        }
    }
    items
}

/// Keeps only initiatives in the selected subset or marked pinned.
pub fn retain_selected_initiatives(
    initiatives: &mut [InitiativeProposal],
    subset_keys: &[String],
) -> Vec<String> {
    let wanted: std::collections::HashSet<&str> =
        subset_keys.iter().map(String::as_str).collect();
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
