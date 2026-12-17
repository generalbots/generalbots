//! Normalizes raw provider tasks into typed planning records (#4289).

use std::collections::HashMap;

use uuid::Uuid;

use crate::project::DependencyType;

use super::errors::{malformed, validation_error, GenerationFailure};
use super::parse::{RawDependency, RawWbsTask};
use super::stable_uuid;
use super::types::*;

#[derive(Debug, Default)]
struct Lookup {
    by_key: HashMap<String, Uuid>,
    by_wbs: HashMap<String, Uuid>,
    name_counts: HashMap<String, usize>,
    name_id: HashMap<String, Uuid>,
}

impl Lookup {
    fn insert_task(&mut self, task: &PlanningTask) {
        if let Some(uid) = task.source_uid.as_deref().filter(|value| !value.is_empty()) {
            self.by_key.insert(uid.to_string(), task.id);
        }
        if !task.wbs.is_empty() {
            self.by_wbs.insert(task.wbs.clone(), task.id);
        }
        *self.name_counts.entry(task.name.clone()).or_insert(0) += 1;
        self.name_id.entry(task.name.clone()).or_insert(task.id);
    }

    fn insert_key(&mut self, key: &str, id: Uuid) {
        let key = key.trim();
        if !key.is_empty() {
            self.by_key.insert(key.to_string(), id);
        }
    }

    fn resolve_stable(&self, reference: &str) -> Option<Uuid> {
        let reference = reference.trim();
        if reference.is_empty() {
            return None;
        }
        if let Ok(id) = Uuid::parse_str(reference) {
            return Some(id);
        }
        if let Some(id) = self.by_key.get(reference) {
            return Some(*id);
        }
        if let Some(id) = self.by_wbs.get(reference) {
            return Some(*id);
        }
        if self.name_counts.get(reference).copied().unwrap_or(0) == 1 {
            return self.name_id.get(reference).copied();
        }
        None
    }

    fn unresolved_dependency(&self, reference: &str, task_id: Uuid) -> GenerationFailure {
        let reference = reference.trim();
        let ambiguous = self.name_counts.get(reference).copied().unwrap_or(0) > 1
            && !self.by_key.contains_key(reference)
            && !self.by_wbs.contains_key(reference);
        if ambiguous {
            validation_error(
                "ambiguous_predecessor",
                format!(
                    "Dependency reference '{reference}' matches repeated task names; use a stable ID"
                ),
                Some(task_id),
            )
        } else {
            validation_error(
                "missing_predecessor",
                format!("Dependency reference '{reference}' was not found"),
                Some(task_id),
            )
        }
    }
}

fn parse_link_type(label: Option<&str>) -> Result<DependencyType, GenerationFailure> {
    let Some(label) = label.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(DependencyType::FinishToStart);
    };
    let key: String = label
        .to_ascii_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    match key.as_str() {
        "finishtostart" | "fs" => Ok(DependencyType::FinishToStart),
        "starttostart" | "ss" => Ok(DependencyType::StartToStart),
        "finishtofinish" | "ff" => Ok(DependencyType::FinishToFinish),
        "starttofinish" | "sf" => Ok(DependencyType::StartToFinish),
        _ => Err(malformed("dependency_type_unknown")),
    }
}

fn parse_kind(label: Option<&str>) -> Result<PlanningTaskKind, GenerationFailure> {
    let Some(label) = label.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(PlanningTaskKind::Work);
    };
    let key: String = label
        .to_ascii_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    match key.as_str() {
        "work" | "task" => Ok(PlanningTaskKind::Work),
        "milestone" | "gate" => Ok(PlanningTaskKind::Milestone),
        "summary" | "phase" => Ok(PlanningTaskKind::Summary),
        _ => Err(malformed("task_kind_unknown")),
    }
}

fn parse_provenance(label: Option<&str>) -> Result<EstimateProvenance, GenerationFailure> {
    let Some(label) = label.map(str::trim).filter(|value| !value.is_empty()) else {
        return Ok(EstimateProvenance::ModelInferred);
    };
    let key: String = label
        .to_ascii_lowercase()
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect();
    match key.as_str() {
        "user" => Ok(EstimateProvenance::User),
        "template" => Ok(EstimateProvenance::Template),
        "modelinferred" | "model" | "inferred" => Ok(EstimateProvenance::ModelInferred),
        "illustrative" => Ok(EstimateProvenance::Illustrative),
        _ => Err(malformed("provenance_unknown")),
    }
}

fn resolve_dependency_reference(
    raw: &RawDependency,
    lookup: &Lookup,
    task_id: Uuid,
) -> Result<Uuid, GenerationFailure> {
    let reference = raw
        .predecessor_id
        .as_deref()
        .or(raw.predecessor_key.as_deref())
        .or(raw.predecessor_wbs.as_deref())
        .or(raw.predecessor_ref.as_deref())
        .or(raw.predecessor_name.as_deref());
    let Some(reference) = reference else {
        return Err(validation_error(
            "missing_predecessor",
            "Dependency has no predecessor reference".to_string(),
            Some(task_id),
        ));
    };
    let reference = reference.trim();
    if raw.predecessor_id.is_some() {
        if let Ok(id) = Uuid::parse_str(reference) {
            return Ok(id);
        }
    }
    if let Some(id) = lookup.resolve_stable(reference) {
        return Ok(id);
    }
    Err(lookup.unresolved_dependency(reference, task_id))
}

fn task_effort(raw: &RawWbsTask) -> Result<Option<EstimateRange>, GenerationFailure> {
    if let Some(raw_effort) = &raw.effort {
        if raw_effort.low_hours.is_none() && raw_effort.high_hours.is_none() {
            return Err(malformed("effort_range_missing"));
        }
        let low = raw_effort
            .low_hours
            .or(raw_effort.high_hours)
            .unwrap_or(0.0);
        let high = raw_effort.high_hours.unwrap_or(low);
        return Ok(Some(EstimateRange {
            low_hours: low,
            high_hours: high,
            confidence: raw_effort.confidence.unwrap_or(0.5),
            provenance: parse_provenance(raw_effort.provenance.as_deref())?,
        }));
    }
    Ok(raw.estimated_hours.map(|hours| EstimateRange {
        low_hours: hours * 0.85,
        high_hours: hours * 1.15,
        confidence: 0.5,
        provenance: EstimateProvenance::ModelInferred,
    }))
}

fn resolve_task_id(raw: &RawWbsTask, index: usize, name: &str, seed: &str) -> Uuid {
    if let Some(id) = raw
        .id
        .as_deref()
        .and_then(|value| Uuid::parse_str(value.trim()).ok())
    {
        return id;
    }
    let stable_key = raw
        .id
        .clone()
        .or_else(|| raw.source_uid.clone())
        .or_else(|| raw.key.clone())
        .or_else(|| raw.wbs.clone().filter(|wbs| !wbs.is_empty()))
        .unwrap_or_else(|| format!("index:{index}:{name}"));
    stable_uuid(seed, &format!("task:{stable_key}"))
}

pub(super) fn parse_tasks(
    raws: Vec<RawWbsTask>,
    seed: &str,
    existing: &[PlanningTask],
) -> Result<Vec<PlanningTask>, GenerationFailure> {
    let mut lookup = Lookup::default();
    for task in existing {
        lookup.insert_task(task);
    }
    let mut tasks: Vec<PlanningTask> = Vec::with_capacity(raws.len());
    for (index, raw) in raws.iter().enumerate() {
        let name = raw
            .name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| malformed("task_name_missing"))?
            .to_string();
        let kind = parse_kind(raw.kind.as_deref())?;
        let effort = task_effort(raw)?;
        let notes = raw
            .notes
            .clone()
            .or_else(|| effort.as_ref().map(EstimateRange::uncertainty_explanation));
        let id = resolve_task_id(raw, index, &name, seed);
        let task = PlanningTask {
            id,
            parent_id: None,
            sibling_order: raw.sibling_order.unwrap_or(index as u32),
            wbs: raw.wbs.clone().unwrap_or_default(),
            outline_level: raw.outline_level.unwrap_or(1).max(1),
            name,
            description: raw
                .description
                .clone()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            deliverable: raw
                .deliverable
                .clone()
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            acceptance_criteria: raw.acceptance_criteria.clone(),
            kind,
            effort,
            required_disciplines: raw.required_disciplines.clone(),
            required_qualifications: raw.required_qualifications.clone(),
            resource_demand: raw.resource_demand.clone(),
            duration_days: raw.duration_days,
            lead_time_days: raw.lead_time_days.unwrap_or(0),
            dependencies: Vec::new(),
            source_uid: raw.source_uid.clone().or_else(|| raw.key.clone()),
            owner_id: raw.owner_id,
            milestone_owner: raw.milestone_owner,
            goal_id: raw.goal_id,
            is_approval_gate: raw.is_approval_gate.unwrap_or(false),
            illustrative_gate: raw.illustrative_gate.unwrap_or(false),
            locked: raw.locked.unwrap_or(false),
            manual: raw.manual.unwrap_or(false),
            pinned: raw.pinned.unwrap_or(false),
            allow_overlap: raw.allow_overlap.unwrap_or(false),
            start_constraint: raw.start_constraint,
            actual_start: raw.actual_start,
            actual_finish: raw.actual_finish,
            percent_complete: raw.percent_complete.unwrap_or(0),
            notes,
        };
        lookup.insert_task(&task);
        if let Some(key) = raw.key.as_deref() {
            lookup.insert_key(key, task.id);
        }
        if let Some(wbs) = raw.wbs.as_deref() {
            lookup.by_wbs.insert(wbs.to_string(), task.id);
        }
        tasks.push(task);
    }
    for (index, raw) in raws.iter().enumerate() {
        let task_id = tasks[index].id;
        let parent = if let Some(reference) = raw.parent_id.as_deref() {
            if let Ok(id) = Uuid::parse_str(reference.trim()) {
                Some(id)
            } else {
                Some(lookup.resolve_stable(reference).ok_or_else(|| {
                    validation_error(
                        "missing_parent",
                        format!(
                            "Task {} references missing parent {reference}",
                            tasks[index].name
                        ),
                        Some(task_id),
                    )
                })?)
            }
        } else if let Some(reference) = raw.parent_key.as_deref() {
            Some(lookup.resolve_stable(reference).ok_or_else(|| {
                validation_error(
                    "missing_parent",
                    format!(
                        "Task {} references missing parent {reference}",
                        tasks[index].name
                    ),
                    Some(task_id),
                )
            })?)
        } else {
            None
        };
        let mut dependencies =
            Vec::with_capacity(raw.dependencies.len() + raw.predecessor_ids.len());
        for dependency in &raw.dependencies {
            let predecessor_id = resolve_dependency_reference(dependency, &lookup, task_id)?;
            dependencies.push(PlanningDependency {
                predecessor_id,
                dependency_type: parse_link_type(dependency.dependency_type.as_deref())?,
                lag_days: dependency.lag_days.unwrap_or(0),
                hard: dependency.hard.unwrap_or(true),
                allow_overlap: dependency.allow_overlap.unwrap_or(false),
            });
        }
        for reference in &raw.predecessor_ids {
            let Some(predecessor_id) = lookup.resolve_stable(reference) else {
                return Err(lookup.unresolved_dependency(reference, task_id));
            };
            dependencies.push(PlanningDependency {
                predecessor_id,
                dependency_type: DependencyType::FinishToStart,
                lag_days: 0,
                hard: true,
                allow_overlap: false,
            });
        }
        tasks[index].parent_id = parent;
        tasks[index].dependencies = dependencies;
    }
    Ok(tasks)
}
