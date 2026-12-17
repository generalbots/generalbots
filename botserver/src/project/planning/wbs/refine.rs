//! Scoped WBS refinement with transactional preview (#4289).

use std::collections::HashSet;

use uuid::Uuid;

use super::stable_uuid;
use super::structure::{recalculate_wbs_codes, validate_wbs};
use super::types::*;

fn normalize_scope(scope: &str) -> String {
    let mut value = scope.trim().to_lowercase();
    for (from, to) in [
        ("ç", "c"),
        ("ã", "a"),
        ("á", "a"),
        ("â", "a"),
        ("à", "a"),
        ("é", "e"),
        ("ê", "e"),
        ("í", "i"),
        ("ó", "o"),
        ("ô", "o"),
        ("õ", "o"),
        ("ú", "u"),
    ] {
        value = value.replace(from, to);
    }
    value
}

fn scope_root(tasks: &[PlanningTask], scope: &str) -> Option<Uuid> {
    let needle = normalize_scope(scope);
    if needle == "all" || needle.is_empty() {
        return tasks
            .iter()
            .find(|t| t.parent_id.is_none())
            .map(|t| t.id);
    }
    // Stable identifiers win over display names so repeated names never
    // redirect a scope to a different task.
    if let Some(task) = tasks
        .iter()
        .find(|t| !t.wbs.is_empty() && normalize_scope(&t.wbs) == needle)
    {
        return Some(task.id);
    }
    if let Some(task) = tasks.iter().find(|t| {
        t.source_uid
            .as_deref()
            .map(|uid| normalize_scope(uid) == needle)
            .unwrap_or(false)
    }) {
        return Some(task.id);
    }
    let mut matches: Vec<&PlanningTask> = tasks
        .iter()
        .filter(|t| normalize_scope(&t.name).contains(&needle))
        .collect();
    if matches.len() > 1 {
        matches.retain(|t| t.parent_id.is_none());
    }
    if matches.len() == 1 {
        return Some(matches[0].id);
    }
    None
}

fn next_sibling_order(tasks: &[PlanningTask], parent: Uuid) -> u32 {
    tasks
        .iter()
        .filter(|t| t.parent_id == Some(parent))
        .map(|t| t.sibling_order)
        .max()
        .map(|m| m + 1)
        .unwrap_or(0)
}

fn refinement_expansion(task: &PlanningTask, normalized: &str) -> Option<u32> {
    let prefix = format!("refine:{normalized}:");
    let rest = task.source_uid.as_deref()?.strip_prefix(&prefix)?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn default_refinement_tasks(
    parent: &PlanningTask,
    order_start: u32,
    seed: &str,
    normalized: &str,
    expansion: u32,
) -> Vec<PlanningTask> {
    let parent_name = parent.name.clone();
    let parent_level = parent.outline_level;
    let disciplines = if parent.required_disciplines.is_empty() {
        vec!["delivery".to_string()]
    } else {
        parent.required_disciplines.clone()
    };
    let discipline = disciplines.first().cloned().unwrap_or_else(|| "delivery".to_string());
    let first_effort = EstimateRange {
        low_hours: 80.0,
        high_hours: 160.0,
        confidence: 0.55,
        provenance: EstimateProvenance::ModelInferred,
    };
    let second_effort = EstimateRange {
        low_hours: 60.0,
        high_hours: 120.0,
        confidence: 0.55,
        provenance: EstimateProvenance::ModelInferred,
    };
    let first_note = first_effort.uncertainty_explanation();
    let second_note = second_effort.uncertainty_explanation();
    vec![
        PlanningTask {
            id: stable_uuid(seed, &format!("refine:{normalized}:{expansion}:a")),
            parent_id: Some(parent.id),
            sibling_order: order_start,
            wbs: String::new(),
            outline_level: parent_level + 1,
            name: format!("{parent_name}: scope and interfaces"),
            description: Some(
                "Scoped refinement generated from the current WBS; review estimates and interfaces."
                    .to_string(),
            ),
            deliverable: Some(format!("Approved {parent_name} scope baseline")),
            acceptance_criteria: vec![
                "Interfaces, assumptions and constraints reviewed by the responsible specialist"
                    .to_string(),
            ],
            kind: PlanningTaskKind::Work,
            effort: Some(first_effort),
            required_disciplines: disciplines.clone(),
            required_qualifications: Vec::new(),
            resource_demand: vec![RoleDemand {
                discipline: discipline.clone(),
                headcount: 2,
                hours: 120.0,
            }],
            duration_days: Some(15),
            lead_time_days: 0,
            dependencies: Vec::new(),
            source_uid: Some(format!("refine:{normalized}:{expansion}:a")),
            owner_id: None,
            milestone_owner: None,
            goal_id: None,
            is_approval_gate: false,
            illustrative_gate: false,
            locked: false,
            manual: false,
            pinned: false,
            allow_overlap: false,
            start_constraint: None,
            actual_start: None,
            actual_finish: None,
            percent_complete: 0,
            notes: Some(first_note),
        },
        PlanningTask {
            id: stable_uuid(seed, &format!("refine:{normalized}:{expansion}:b")),
            parent_id: Some(parent.id),
            sibling_order: order_start + 1,
            wbs: String::new(),
            outline_level: parent_level + 1,
            name: format!("{parent_name}: execution and verification"),
            description: Some(
                "Scoped refinement generated from the current WBS; review estimates and verification evidence."
                    .to_string(),
            ),
            deliverable: Some(format!("Verified {parent_name} output")),
            acceptance_criteria: vec![
                "Deliverable evidence reviewed and accepted by the responsible specialist"
                    .to_string(),
            ],
            kind: PlanningTaskKind::Work,
            effort: Some(second_effort),
            required_disciplines: disciplines,
            required_qualifications: Vec::new(),
            resource_demand: vec![RoleDemand {
                discipline,
                headcount: 1,
                hours: 80.0,
            }],
            duration_days: Some(10),
            lead_time_days: 0,
            dependencies: Vec::new(),
            source_uid: Some(format!("refine:{normalized}:{expansion}:b")),
            owner_id: None,
            milestone_owner: None,
            goal_id: None,
            is_approval_gate: false,
            illustrative_gate: false,
            locked: false,
            manual: false,
            pinned: false,
            allow_overlap: false,
            start_constraint: None,
            actual_start: None,
            actual_finish: None,
            percent_complete: 0,
            notes: Some(second_note),
        },
    ]
}

/// Applies a scoped refinement only after validating the whole candidate
/// tree. On any validation failure the original tasks are left untouched.
pub fn try_refine_scope(
    tasks: &mut Vec<PlanningTask>,
    scope: &str,
    seed: &str,
    new_tasks: &[PlanningTask],
) -> Result<WbsChangePreview, WbsValidation> {
    let mut preview = WbsChangePreview {
        scope: scope.to_string(),
        ..WbsChangePreview::default()
    };
    let Some(root_id) = scope_root(tasks, scope) else {
        preview.summary = format!("Escopo '{}' nao encontrado; nada foi alterado.", scope);
        preview.preserved = tasks.iter().map(|t| t.id).collect();
        return Ok(preview);
    };
    if let Some(root) = tasks.iter().find(|t| t.id == root_id) {
        if root.locked || root.manual {
            preview.summary = "Escopo bloqueado ou manual preservado.".to_string();
            preview.preserved = tasks.iter().map(|t| t.id).collect();
            return Ok(preview);
        }
    }
    let normalized = normalize_scope(scope);
    let existing_refinement: Vec<Uuid> = tasks
        .iter()
        .filter(|t| refinement_expansion(t, &normalized).is_some())
        .map(|t| t.id)
        .collect();
    let expansion = tasks
        .iter()
        .filter_map(|t| refinement_expansion(t, &normalized))
        .max()
        .unwrap_or(0)
        + 1;
    let has_children: HashSet<Uuid> = tasks.iter().filter_map(|t| t.parent_id).collect();
    let parent_id = if existing_refinement.is_empty() {
        root_id
    } else {
        let leaf = tasks
            .iter()
            .filter(|t| existing_refinement.contains(&t.id))
            .filter(|t| t.kind == PlanningTaskKind::Work)
            .filter(|t| !t.locked && !t.manual)
            .filter(|t| !has_children.contains(&t.id))
            .max_by_key(|t| (t.outline_level, t.wbs.clone()))
            .map(|t| t.id);
        leaf.or_else(|| {
            tasks
                .iter()
                .filter(|t| existing_refinement.contains(&t.id))
                .filter(|t| t.kind == PlanningTaskKind::Work)
                .filter(|t| !t.locked && !t.manual)
                .max_by_key(|t| (t.outline_level, t.wbs.clone()))
                .map(|t| t.id)
        })
        .unwrap_or(root_id)
    };
    let Some(parent) = tasks.iter().find(|t| t.id == parent_id).cloned() else {
        preview.summary = "Escopo pai nao encontrado; nada foi alterado.".to_string();
        preview.preserved = tasks.iter().map(|t| t.id).collect();
        return Ok(preview);
    };
    let mut order = next_sibling_order(tasks, parent_id);
    let mut injected = if new_tasks.is_empty() {
        default_refinement_tasks(&parent, order, seed, &normalized, expansion)
    } else {
        new_tasks.to_vec()
    };
    let existing_ids: HashSet<Uuid> = tasks.iter().map(|t| t.id).collect();
    let mut new_ids: HashSet<Uuid> = HashSet::new();
    for (index, task) in injected.iter_mut().enumerate() {
        if task.id.is_nil() {
            let key = task
                .source_uid
                .clone()
                .filter(|key| !key.is_empty())
                .or_else(|| {
                    if task.wbs.is_empty() {
                        None
                    } else {
                        Some(task.wbs.clone())
                    }
                })
                .unwrap_or_else(|| task.name.clone());
            let mut attempt = 0usize;
            let mut candidate = stable_uuid(
                seed,
                &format!("refine:{normalized}:inject:{index}:{key}:{attempt}"),
            );
            while existing_ids.contains(&candidate) || new_ids.contains(&candidate) {
                attempt += 1;
                candidate = stable_uuid(
                    seed,
                    &format!("refine:{normalized}:inject:{index}:{key}:{attempt}"),
                );
            }
            task.id = candidate;
        }
        new_ids.insert(task.id);
    }
    for task in injected.iter_mut() {
        if task.parent_id.is_none() {
            task.parent_id = Some(parent_id);
            task.sibling_order = order;
            order = order.saturating_add(1);
        } else if task.parent_id == Some(parent_id) {
            task.sibling_order = order;
            order = order.saturating_add(1);
        }
    }
    let mut candidate = tasks.clone();
    candidate.extend(injected);
    recalculate_wbs_codes(&mut candidate);
    let validation = validate_wbs(&candidate);
    if !validation.valid {
        return Err(validation);
    }
    let added: Vec<Uuid> = candidate
        .iter()
        .map(|t| t.id)
        .filter(|id| !existing_ids.contains(id))
        .collect();
    let preserved: Vec<Uuid> = tasks.iter().map(|t| t.id).collect();
    *tasks = candidate;
    preview.added = added;
    preview.updated.push(root_id);
    preview.preserved = preserved;
    preview.summary = format!(
        "Escopo '{}': {} tarefa(s) adicionada(s); IDs existentes preservados.",
        scope,
        preview.added.len()
    );
    Ok(preview)
}

/// Compatibility wrapper used by the turn handler: an invalid candidate is
/// reported in the preview and never replaces the last valid draft.
pub fn refine_scope(
    tasks: &mut Vec<PlanningTask>,
    scope: &str,
    seed: &str,
    new_tasks: &[PlanningTask],
) -> WbsChangePreview {
    match try_refine_scope(tasks, scope, seed, new_tasks) {
        Ok(preview) => preview,
        Err(validation) => WbsChangePreview {
            scope: scope.to_string(),
            added: Vec::new(),
            updated: Vec::new(),
            preserved: tasks.iter().map(|t| t.id).collect(),
            removed: Vec::new(),
            summary: format!(
                "Refinamento recusado; rascunho valido anterior preservado: {}",
                super::structure::validation_summary(&validation)
            ),
        },
    }
}
