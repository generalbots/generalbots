//! Draft-derived blockers, proposals and drill-downs for #4300.

use super::cascade::stable_item_id;
use super::types::*;
use chrono::{Duration, Utc};
use uuid::Uuid;

pub(super) fn is_restricted_role(role: &str) -> bool {
    matches!(
        role.trim().to_ascii_lowercase().as_str(),
        "restricted_manager" | "restricted_viewer" | "read_only_observer" | "observer"
    )
}

fn owner_text(owner: Option<Uuid>) -> String {
    owner
        .map(|id| id.to_string())
        .unwrap_or_else(|| "unassigned".to_string())
}

fn push_drill_down(rows: &mut Vec<ReviewDiffRow>, row: ReviewDiffRow) {
    if !rows
        .iter()
        .any(|existing| existing.app == row.app && existing.item_key == row.item_key)
    {
        rows.push(row);
    }
}

pub(super) fn draft_blockers(draft: &GrowthPlanDraft) -> Vec<BlockerHypothesis> {
    let mut blockers = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for item in &draft.work_items {
        let reason = item.unassigned_reason.as_deref();
        let missing_owner = item.accountable_owner_id.is_none();
        if reason.is_none() && !missing_owner {
            continue;
        }
        if !seen.insert(item.item_key.clone()) {
            continue;
        }
        let unit_name = item.unit_id.and_then(|unit_id| {
            draft
                .org_units
                .iter()
                .find(|unit| unit.id == unit_id)
                .map(|unit| unit.name.clone())
        });
        let project_id = item
            .initiative_key
            .as_deref()
            .and_then(|key| draft.initiatives.iter().find(|item| item.item_key == key))
            .and_then(|initiative| initiative.existing_project_id);
        let description = if let Some(reason) = reason.filter(|value| !value.trim().is_empty()) {
            format!("Blocked task {}: {reason}", item.title)
        } else {
            format!("Task {} has no accountable owner", item.title)
        };
        blockers.push(BlockerHypothesis {
            id: format!("blocker:task:{}", item.item_key),
            unit_id: item.unit_id,
            unit_name,
            key_result_key: item.key_result_key.clone(),
            project_id,
            task_id: item.linked_task_id.or(Some(item.stable_task_id)),
            owner_id: item.accountable_owner_id,
            description,
            evidence: vec![format!("tasks:{}", item.item_key)],
            is_hypothesis: true,
            label: "hypothesis".to_string(),
        });
    }
    for unassigned in &draft.assignment_preview.unassigned {
        if !seen.insert(unassigned.work_item_key.clone()) {
            continue;
        }
        let item = draft
            .work_items
            .iter()
            .find(|item| item.item_key == unassigned.work_item_key);
        blockers.push(BlockerHypothesis {
            id: format!("blocker:unassigned:{}", unassigned.work_item_key),
            unit_id: unassigned.unit_id,
            unit_name: unassigned.unit_id.and_then(|unit_id| {
                draft
                    .org_units
                    .iter()
                    .find(|unit| unit.id == unit_id)
                    .map(|unit| unit.name.clone())
            }),
            key_result_key: item.and_then(|item| item.key_result_key.clone()),
            project_id: item
                .and_then(|item| item.initiative_key.as_deref())
                .and_then(|key| draft.initiatives.iter().find(|entry| entry.item_key == key))
                .and_then(|initiative| initiative.existing_project_id),
            task_id: item.and_then(|item| item.linked_task_id.or(Some(item.stable_task_id))),
            owner_id: item.and_then(|item| item.accountable_owner_id),
            description: format!(
                "Unassigned work {} ({:.1}h): {}",
                item.map(|entry| entry.title.as_str())
                    .unwrap_or(unassigned.work_item_key.as_str()),
                unassigned.hours,
                unassigned.reason
            ),
            evidence: vec![format!("tasks:{}", unassigned.work_item_key)],
            is_hypothesis: true,
            label: "hypothesis".to_string(),
        });
    }
    for initiative in &draft.initiatives {
        let reason = initiative
            .infeasible_reason
            .as_deref()
            .or_else(|| initiative.excluded_reason.as_deref());
        let Some(reason) = reason.filter(|value| !value.trim().is_empty()) else {
            continue;
        };
        blockers.push(BlockerHypothesis {
            id: format!("blocker:initiative:{}", initiative.item_key),
            unit_id: initiative.team_ids.first().copied(),
            unit_name: None,
            key_result_key: initiative.key_result_keys.first().cloned(),
            project_id: initiative.existing_project_id,
            task_id: None,
            owner_id: initiative.accountable_sponsor_id,
            description: format!("Initiative {}: {reason}", initiative.title),
            evidence: vec![format!("project:{}", initiative.item_key)],
            is_hypothesis: true,
            label: "hypothesis".to_string(),
        });
    }
    if blockers.is_empty() && draft.revenue.absolute_target.is_some() {
        blockers.push(BlockerHypothesis {
            id: "blocker:gap:unconfirmed".to_string(),
            unit_id: None,
            unit_name: None,
            key_result_key: None,
            project_id: None,
            task_id: None,
            owner_id: None,
            description: "No confirmed blocker is attached to the revenue gap; treat any cause as a hypothesis until evidence is linked".to_string(),
            evidence: Vec::new(),
            is_hypothesis: true,
            label: "hypothesis".to_string(),
        });
    }
    blockers.truncate(32);
    blockers
}

pub(super) fn draft_proposals(draft: &GrowthPlanDraft, now: chrono::DateTime<Utc>) -> Vec<CorrectiveProposal> {
    let mut proposals = Vec::new();
    let today = now.date_naive();
    let total_free: f64 = draft
        .assignment_preview
        .people
        .iter()
        .filter_map(|person| person.available_hours)
        .filter(|hours| *hours > 0.0)
        .sum();
    if total_free > 0.0 {
        let deadline = draft
            .revenue
            .target_window_end
            .filter(|date| *date >= today)
            .unwrap_or_else(|| today + Duration::days(7));
        let reuses = draft
            .initiatives
            .iter()
            .find(|initiative| initiative.included)
            .map(|initiative| initiative.item_key.clone());
        proposals.push(CorrectiveProposal {
            id: stable_item_id(draft.draft_id, "proposal:capacity:reallocate").to_string(),
            title: "Move available capacity to recovery actions".to_string(),
            unit_id: draft
                .org_units
                .iter()
                .find(|unit| unit.included && unit.kind == "department")
                .map(|unit| unit.id),
            action: "Reprioritize existing work and move available capacity to at-risk key results before approving new hires".to_string(),
            start_date: Some(today),
            deadline: Some(deadline),
            projected_benefit: "hypothesis: protects part of the remaining revenue gap using existing capacity; verify with the next trusted measurement".to_string(),
            cost: "existing payroll only; no new hire".to_string(),
            deadline_risk: if deadline > today + Duration::days(7) {
                "low if capacity is reassigned this week".to_string()
            } else {
                "medium; deadline is within seven days".to_string()
            },
            new_workload_hours: (total_free * 100.0).round() / 100.0,
            assumptions: vec![
                "capacity comes from the current assignment preview; confirm bookings before approval".to_string(),
            ],
            requires_approval: true,
            reuses_existing_action_key: reuses.clone(),
            automatically_sends_reminders: false,
            automatically_rewrites_targets: false,
            status: "proposed".to_string(),
        });
    }
    if let Some(initiative) = draft
        .initiatives
        .iter()
        .find(|initiative| {
            initiative.included
                && (initiative.title.to_ascii_lowercase().contains("campaign")
                    || initiative.kind.to_ascii_lowercase().contains("campaign")
                    || initiative
                        .title
                        .to_ascii_lowercase()
                        .contains("marketing"))
        })
        .or_else(|| draft.initiatives.iter().find(|initiative| initiative.included))
    {
        let deadline = initiative
            .finish_date
            .or(draft.revenue.target_window_end)
            .filter(|date| *date >= today)
            .unwrap_or_else(|| today + Duration::days(14));
        let hours: f64 = initiative.wbs.iter().map(|row| row.effort_hours).sum();
        proposals.push(CorrectiveProposal {
            id: stable_item_id(
                draft.draft_id,
                &format!("proposal:reprioritize:{}", initiative.item_key),
            )
            .to_string(),
            title: format!("Reprioritize {}", initiative.title),
            unit_id: initiative.team_ids.first().copied(),
            action: format!(
                "Re-scope and start {} earlier using existing owners and capacity",
                initiative.title
            ),
            start_date: Some(today),
            deadline: Some(deadline),
            projected_benefit: "hypothesis: brings forward the expected contribution without changing the approved target".to_string(),
            cost: "internal reallocation; no incremental hire".to_string(),
            deadline_risk: "medium if dependencies slip; confirm before approval".to_string(),
            new_workload_hours: (hours * 100.0).round() / 100.0,
            assumptions: vec![
                "uses the existing initiative scope and accountable owner".to_string(),
            ],
            requires_approval: true,
            reuses_existing_action_key: Some(initiative.item_key.clone()),
            automatically_sends_reminders: false,
            automatically_rewrites_targets: false,
            status: "proposed".to_string(),
        });
    }
    proposals
}

pub(super) fn add_draft_drill_downs(request: &mut ReconcileRequest, draft: &GrowthPlanDraft) {
    for objective in &draft.objectives {
        for key_result in &objective.key_results {
            push_drill_down(
                &mut request.drill_downs,
                ReviewDiffRow {
                    app: "goals".to_string(),
                    item_key: key_result.item_key.clone(),
                    action: "inspect".to_string(),
                    title: key_result.title.clone(),
                    detail: format!(
                        "key result {}; owner {}; target {}; {}",
                        key_result.item_key,
                        owner_text(key_result.owner_id),
                        key_result
                            .target
                            .clone()
                            .unwrap_or_else(|| "unset".to_string()),
                        key_result.rationale
                    ),
                    linked_id: key_result
                        .owner_id
                        .or(objective.reused_objective_id)
                        .or(Some(objective.id)),
                    drill_down: format!("goals:key_result:{}", key_result.item_key),
                    included: true,
                },
            );
        }
    }
    for initiative in &draft.initiatives {
        push_drill_down(
            &mut request.drill_downs,
            ReviewDiffRow {
                app: if initiative.kind == "simple_task" {
                    "tasks".to_string()
                } else {
                    "project".to_string()
                },
                item_key: initiative.item_key.clone(),
                action: if initiative.included {
                    "inspect".to_string()
                } else {
                    "excluded".to_string()
                },
                title: initiative.title.clone(),
                detail: format!(
                    "initiative {}; sponsor {}; teams {}; {}",
                    initiative.item_key,
                    owner_text(initiative.accountable_sponsor_id),
                    initiative
                        .team_ids
                        .iter()
                        .map(|id| id.to_string())
                        .collect::<Vec<_>>()
                        .join(","),
                    initiative.why_needed
                ),
                linked_id: initiative
                    .existing_project_id
                    .or(Some(initiative.initiative_id)),
                drill_down: initiative
                    .project_deep_link
                    .clone()
                    .unwrap_or_else(|| initiative.return_deep_link.clone()),
                included: initiative.included,
            },
        );
    }
    for item in &draft.work_items {
        let blocked = item.unassigned_reason.is_some() || item.accountable_owner_id.is_none();
        push_drill_down(
            &mut request.drill_downs,
            ReviewDiffRow {
                app: "tasks".to_string(),
                item_key: item.item_key.clone(),
                action: if blocked {
                    "blocked".to_string()
                } else {
                    "inspect".to_string()
                },
                title: item.title.clone(),
                detail: format!(
                    "task {}; owner {}; unit {}; due {}; completion credits revenue: {}",
                    item.item_key,
                    owner_text(item.accountable_owner_id),
                    owner_text(item.unit_id),
                    item.due_date
                        .map(|date| date.to_string())
                        .unwrap_or_else(|| "unset".to_string()),
                    item.completion_credits_revenue
                ),
                linked_id: item.linked_task_id.or(Some(item.stable_task_id)),
                drill_down: format!("tasks:{}", item.item_key),
                included: true,
            },
        );
    }
    for unit in draft
        .org_units
        .iter()
        .filter(|unit| unit.included && unit.kind != "company")
    {
        push_drill_down(
            &mut request.drill_downs,
            ReviewDiffRow {
                app: "goals".to_string(),
                item_key: format!("owner:{}", unit.id),
                action: "inspect".to_string(),
                title: format!("{} owner", unit.name),
                detail: format!("owner {}", owner_text(unit.lead_user_id)),
                linked_id: unit.lead_user_id,
                drill_down: format!("goals:unit:{}", unit.id),
                included: true,
            },
        );
    }
    for component in &draft.contributions {
        let Some(evidence) = component
            .evidence
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        push_drill_down(
            &mut request.drill_downs,
            ReviewDiffRow {
                app: "evidence".to_string(),
                item_key: format!("evidence:{evidence}"),
                action: "inspect".to_string(),
                title: format!("Evidence for {}", component.unit_name),
                detail: format!("component {}; evidence {}", component.item_key, evidence),
                linked_id: Some(component.unit_id),
                drill_down: format!("evidence:{evidence}"),
                included: true,
            },
        );
    }
}

